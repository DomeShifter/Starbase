//! Card 336 S5: the gate refuses what it does not know. What the server alone may say
//! (`refused`, `can_restore`) never comes from the caller, `space` only where the row's rule reads
//! it, and a request no rule of the gate judged stops there instead of reaching the store.
use std::collections::HashMap;

use serde_json::{Value, json};

use crate::store::Caller;
use crate::tests::{app, cookie_of, owned, post, send};
use crate::{Shared, auth, gate, store};

const VIC: &str = "s336jvic";

fn words(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
}

/// What the gate says: the query and the caller it hands on, or the status and body it refuses with.
async fn ask(
    app: &Shared,
    m: &str,
    p: &[&str],
    q: &[(&str, &str)],
    me: Option<&str>,
    body: Value,
) -> Result<(HashMap<String, String>, Caller), (u16, Value)> {
    let q = q.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let me = me.map(|n| auth::users(&app.store).into_iter().find(|u| u.username == n).unwrap());
    match gate(app, m, &words(p), q, me, &serde_json::to_vec(&body).unwrap()).await {
        Ok(passed) => Ok(passed),
        Err(r) => {
            let code = r.status().as_u16();
            let b = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
            Err((code, serde_json::from_slice(&b).unwrap_or(Value::Null)))
        }
    }
}

/// The owner's document with one earlier version, shared with Vic to view:
/// (app, address, owner's cookie, Vic's cookie, file id).
async fn shared_doc() -> (Shared, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let pw = "s336jpassword";
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": VIC, "name": "Vic", "password": pw})).await.status, 200);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": VIC, "password": pw})).await);
    let id = send(&app, &ip, "POST", "/api/files?name=Letter.docx", &boss, &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {VIC: "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &[("if-match", "*")], b"two".to_vec()).await.status, 200);
    (app, ip, boss, vic, id)
}

/// Asked straight at the gate, so the store's own "not found" can't hide a gate that lets it by.
#[tokio::test]
async fn the_gate_refuses_a_store_route_with_no_rule() {
    let no = Err((404, json!({"error": "not found"})));
    let (owner, _, _) = owned().await;
    for (app, me) in [(&owner, Some("boss")), (&app(false), None)] {
        // No row at all, and rows whose own handler never hands anything on to the store.
        for (m, p) in [
            ("GET", &["no-such-route"][..]),
            ("POST", &["no-such-route", "x"]),
            ("PUT", &["home-start"]),
            ("DELETE", &["photos", "status"]),
            ("PUT", &["files", "x", "thumb"]),
        ] {
            assert_eq!(ask(app, m, p, &[], me, Value::Null).await, no, "{m} {p:?} signed in: {}", me.is_some());
        }
        // Positive control: the same question about rows with a rule goes on.
        for (m, p) in [("GET", &["files"][..]), ("GET", &["transfers"]), ("GET", &["usage"]), ("GET", &["bin"])] {
            assert!(ask(app, m, p, &[], me, Value::Null).await.is_ok(), "{m} {p:?} signed in: {}", me.is_some());
        }
    }
    // A row with a rule, but a request none of its arms judge.
    for m in ["PUT", "PATCH", "DELETE"] {
        assert_eq!(ask(&owner, m, &["files"], &[], Some("boss"), Value::Null).await, no, "{m} files");
    }
}

/// Asked straight at the gate: over HTTP the sign-in check before it answers first and hides this one.
#[tokio::test]
async fn the_gate_itself_refuses_nobody_signed_in() {
    let (app, _, _) = owned().await;
    for (m, p) in [("GET", &["files"][..]), ("POST", &["files"]), ("GET", &["bin"]), ("GET", &["usage"]), ("GET", &["transfers"])] {
        assert_eq!(ask(&app, m, p, &[], None, Value::Null).await, Err((401, json!({"error": "please sign in"}))), "{m} {p:?}");
        assert!(ask(&app, m, p, &[], Some("boss"), Value::Null).await.is_ok(), "positive control: {m} {p:?} signed in");
    }
}

/// Taking a file or folder into another space, and whatever the check has no arm for, is the owner's.
#[tokio::test]
async fn an_editor_does_not_do_what_only_the_owner_may() {
    let (app, ip, boss, _, id) = shared_doc().await;
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=boss&name=Plans", &boss, &[], vec![]).await.status, 201);
    for uri in [format!("/api/files/{id}/sharing"), "/api/folders/sharing?path=boss/Plans".to_string()] {
        let g = post(&app, &ip, &uri, &boss, json!({"people": {VIC: "edit"}})).await;
        assert_eq!(g.status, 200, "{uri}: {:?}", g.json);
    }
    let (file, act) = (["files", id.as_str(), "move"], ["files", id.as_str(), "no-such-act"]);
    let folder = [("path", "boss/Plans"), ("to", VIC)];
    let no = Err((403, json!({"error": "Only its owner can do that."})));
    for (p, q) in [(&file[..], &[("folder", VIC)][..]), (&["folders", "move"], &folder), (&act, &[])] {
        assert_eq!(ask(&app, "POST", p, q, Some(VIC), Value::Null).await, no, "{p:?}");
    }
    // Positive controls: what an editor may do goes on, and so does the owner.
    assert!(ask(&app, "POST", &["files", &id, "rename"], &[], Some(VIC), Value::Null).await.is_ok(), "an editor renames");
    for (p, q) in [(&file[..], &[("folder", "boss/Plans")][..]), (&act, &[])] {
        assert!(ask(&app, "POST", p, q, Some("boss"), Value::Null).await.is_ok(), "the owner: {p:?}");
    }
    // Many at once: the file is refused with its reason, for the editor only.
    let many = |to: &str| json!({"op": "move", "items": [{"id": id, "folder": to}]});
    let (_, by) = ask(&app, "POST", &["files", "batch"], &[], Some(VIC), many(VIC)).await.unwrap();
    assert_eq!(by.refused.map(Value::Object), Some(json!({(id.as_str()): "Only its owner can move it into someone else's folder."})));
    let (_, by) = ask(&app, "POST", &["files", "batch"], &[], Some("boss"), many("boss/Plans")).await.unwrap();
    assert_eq!(by.refused, Some(Default::default()));
}

/// Asked straight at the gate: over HTTP the store or an earlier step refuses these too and hides it.
#[tokio::test]
async fn the_gate_itself_guards_bins_drive_tops_and_unlisted_ids() {
    let (app, ip, _, vic, id) = shared_doc().await;
    // Only the owner of a space deletes in its Bin for good.
    let no = Err((403, json!({"error": "Only its owner can delete things there for good."})));
    assert_eq!(ask(&app, "DELETE", &["bin"], &[("space", "boss")], Some(VIC), Value::Null).await, no);
    assert!(ask(&app, "DELETE", &["bin"], &[("space", "boss")], Some("boss"), Value::Null).await.is_ok(), "control: one's own Bin");
    // A drive's own folder keeps its name, for its Manager too.
    let made = post(&app, &ip, "/api/drives", &vic, json!({"name": "Vics"})).await;
    let top = format!("+{}", made.json["id"].as_str().unwrap_or_else(|| panic!("no drive: {} {}", made.status, made.json)));
    let g = send(&app, &ip, "POST", &format!("/api/folders?path=%2B{}&name=Plans", &top[1..]), &vic, &[], vec![]).await;
    assert_eq!(g.status, 201, "{}", g.json);
    let fixed = Err((403, json!({"error": crate::sharing::DRIVE_FIXED})));
    for (m, p) in [("POST", &["folders", "rename"][..]), ("DELETE", &["folders"])] {
        assert_eq!(ask(&app, m, p, &[("path", &top)], Some(VIC), Value::Null).await, fixed, "{m} {p:?}");
        let inside = format!("{top}/Plans");
        assert!(ask(&app, m, p, &[("path", &inside)], Some(VIC), Value::Null).await.is_ok(), "control: a folder in it, {m} {p:?}");
    }
    // The server owner holds every id, so one the list does not have is refused here.
    let none = Err((404, json!({"error": "no such file"})));
    assert_eq!(ask(&app, "GET", &["files", "0000aaaa"], &[], Some("boss"), Value::Null).await, none);
    assert!(ask(&app, "GET", &["files", &id], &[], Some("boss"), Value::Null).await.is_ok(), "control: a file there is");
    // So is one that was moved by hand into a drive he is not in, while the list still has the old place.
    std::fs::rename(app.store.full("boss/Letter.docx"), app.store.full(&format!("{top}/Letter.docx"))).unwrap();
    assert_eq!(app.store.index().get(&id).map(String::as_str), Some("boss/Letter.docx"), "the list lags");
    assert_eq!(ask(&app, "GET", &["files", &id], &[], Some("boss"), Value::Null).await, none);
}

/// A viewer allows no import into the file; an editor may, from a sheet of their own.
#[tokio::test]
async fn a_viewer_allows_no_import_into_the_file() {
    let (app, ip, boss, vic, id) = shared_doc().await;
    let up = send(&app, &ip, "POST", "/api/files?name=Mine.csv&as_is=1", &vic, &[], b"1\n".to_vec()).await;
    let mine = up.json["id"].as_str().unwrap_or_else(|| panic!("no upload: {} {}", up.status, up.json)).to_string();
    let p = ["files", id.as_str(), "imports"];
    let body = json!({"source": mine});
    let no = Err((403, json!({"error": "You can only view that."})));
    assert_eq!(ask(&app, "POST", &p, &[], Some(VIC), body.clone()).await, no);
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {VIC: "edit"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let yes = Err((200, json!({"allowed": true, "source": mine})));
    assert_eq!(ask(&app, "POST", &p, &[], Some(VIC), body).await, yes, "control: an editor may");
}

/// Pictures from the web stay blocked in someone else's file until the person allows them.
#[tokio::test]
async fn web_pictures_are_blocked_in_someone_elses_file() {
    let (app, _, _, _, id) = shared_doc().await;
    for (who, allowed) in [(VIC, false), ("boss", true)] {
        let got = ask(&app, "GET", &["files", &id, "external"], &[], Some(who), Value::Null).await;
        assert_eq!(got, Err((200, json!({"allowed": allowed}))), "{who}");
    }
}

/// A folder one may only view takes in no folder, moved or copied, not even one's own.
#[tokio::test]
async fn a_view_only_folder_takes_no_folder_in() {
    let (app, ip, boss, vic, _) = shared_doc().await;
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=boss&name=Plans", &boss, &[], vec![]).await.status, 201);
    let g = post(&app, &ip, "/api/folders/sharing?path=boss/Plans", &boss, json!({"people": {VIC: "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(send(&app, &ip, "POST", &format!("/api/folders?path={VIC}&name=Stuff"), &vic, &[], vec![]).await.status, 201);
    let stuff = format!("{VIC}/Stuff");
    let no = Err((403, json!({"error": "You can only view that."})));
    for act in ["move", "copy"] {
        let into = |to| [("path", stuff.as_str()), ("to", to)];
        assert_eq!(ask(&app, "POST", &["folders", act], &into("boss/Plans"), Some(VIC), Value::Null).await, no, "{act}");
        assert!(ask(&app, "POST", &["folders", act], &into(VIC), Some(VIC), Value::Null).await.is_ok(), "control: {act} in one's own space");
    }
}

#[tokio::test]
async fn a_viewer_cannot_send_can_restore() {
    let (app, ip, boss, vic, id) = shared_doc().await;
    let h = send(&app, &ip, "GET", &format!("/api/files/{id}/history?can_restore=1"), &vic, &[], vec![]).await;
    assert_eq!((h.status, &h.json["can_restore"]), (200, &json!(false)), "{:?}", h.json);
    for tail in ["history", "versions"] {
        let (_, by) = ask(&app, "GET", &["files", &id, tail], &[("can_restore", "1")], Some(VIC), Value::Null).await.unwrap();
        assert!(!by.can_restore, "{tail}");
    }
    // A row that does not say it itself never passes the caller's on.
    let (q, by) = ask(&app, "GET", &["files", &id], &[("can_restore", "1"), ("keep", "me")], Some(VIC), Value::Null).await.unwrap();
    assert_eq!((by.can_restore, q.get("can_restore"), q.get("keep").map(String::as_str)), (false, None, Some("me")), "{q:?}");
    let v = send(&app, &ip, "GET", &format!("/api/files/{id}/history"), &boss, &[], vec![]).await.json;
    assert_eq!(v["can_restore"], true, "positive control: the owner may: {v}");
    let v = v["versions"][0]["v"].as_str().unwrap();
    let r = send(&app, &ip, "POST", &format!("/api/files/{id}/versions/{v}/restore?can_restore=1"), &vic, &[], vec![]).await;
    assert_eq!(r.status, 403, "{:?}", r.json);
}

/// The store asked with nobody's word on it says no (the gate always says it for a history).
#[tokio::test]
async fn the_store_reads_a_missing_can_restore_as_no() {
    let (app, _, _, _, id) = shared_doc().await;
    // In the address it is a setting nobody reads; only the gate's word counts.
    for (sent, said, want) in [(None, false, false), (Some("1"), false, false), (Some("0"), true, true), (None, true, true)] {
        let q: HashMap<String, String> = sent.map(|v| ("can_restore".to_string(), v.to_string())).into_iter().collect();
        let by = Caller { can_restore: said, ..Default::default() };
        let Ok(store::Reply::Json(v, 200)) = app.store.route("GET", &words(&["files", &id, "history"]), &q, &by, None, b"") else {
            panic!("no history for {sent:?}")
        };
        assert_eq!(v["can_restore"], want, "{sent:?} {said}");
    }
}

#[tokio::test]
async fn a_caller_cannot_send_refused() {
    let (owner, _, _, _, id) = shared_doc().await;
    // Rows that never set it: gone, not handed on.
    for (m, p) in [("GET", vec!["files"]), ("GET", vec!["files", id.as_str()]), ("GET", vec!["files", "batch"]), ("GET", vec!["transfers"])] {
        let (q, by) = ask(&owner, m, &p, &[("refused", "{}"), ("keep", "me")], Some("boss"), Value::Null).await.unwrap();
        assert_eq!((by.refused, q.get("refused"), q.get("keep").map(String::as_str)), (None, None, Some("me")), "{m} {p:?}");
    }
    // The one that does: the gate's own answer, not the caller's.
    let q = ask(&owner, "POST", &["files", "batch"], &[("refused", "{\"x\":\"no\"}")], Some("boss"), json!({"op": "bin", "ids": [id]})).await;
    assert_eq!(q.unwrap().1.refused, Some(Default::default()));

    // Sign-in off, over HTTP: a refusal the caller made up used to be believed.
    let app = app(false);
    let id = send(&app, "10.9.9.9", "POST", "/api/files?name=Sums.txt", "", &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    let made_up: String = form_urlencoded::byte_serialize(json!({(id.as_str()): "made up"}).to_string().as_bytes()).collect();
    let g = post(&app, "10.9.9.9", &format!("/api/files/batch?refused={made_up}"), "", json!({"op": "bin", "ids": [id]})).await;
    assert_eq!(g.status, 202, "{:?}", g.json);
    let uri = format!("/api/files/batch/{}", g.json["job"].as_str().unwrap());
    let mut end = Value::Null;
    for _ in 0..500 {
        end = send(&app, "10.9.9.9", "GET", &uri, "", &[], vec![]).await.json;
        if end["state"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!((&end["binned"], end["failed"].as_array().map(Vec::len)), (&json!(1), Some(0)), "{end}");
}

/// With sign-in off there is one person and everything is theirs: they may restore, whatever is sent.
#[tokio::test]
async fn with_sign_in_off_the_history_can_be_restored() {
    let app = app(false);
    let id = send(&app, "10.9.9.8", "POST", "/api/files?name=Sums.txt", "", &[], b"one".to_vec()).await.json["id"].as_str().unwrap().to_string();
    for uri in ["history", "versions", "history?can_restore=0"] {
        let h = send(&app, "10.9.9.8", "GET", &format!("/api/files/{id}/{uri}"), "", &[], vec![]).await;
        assert_eq!(h.status, 200, "{uri}: {:?}", h.json);
        if uri != "versions" {
            assert_eq!(h.json["can_restore"], true, "{uri}: {:?}", h.json);
        }
    }
}

/// `?space=` is read only where the row's rule says so (the Bin, which checks whose it is).
#[tokio::test]
async fn space_is_taken_only_by_the_bin() {
    let (app, _, _, _, id) = shared_doc().await;
    let sent = [("space", "boss")];
    for p in [&["files"][..], &["files", &id], &["transfers"]] {
        let (q, by) = ask(&app, "GET", p, &sent, Some(VIC), Value::Null).await.unwrap();
        assert_eq!((by.space.as_str(), q.get("space")), ("", None), "{p:?}");
    }
    let (_, by) = ask(&app, "GET", &["usage"], &sent, Some(VIC), Value::Null).await.unwrap();
    assert_eq!(by.space, VIC, "always one's own storage");
    let (_, by) = ask(&app, "GET", &["bin"], &sent, Some(VIC), Value::Null).await.unwrap();
    assert_eq!(by.space, "boss", "positive control: the store then shows only what Vic may see there");
}

/// A new file from a template is an upload into `?folder=`: a viewer of that folder is refused.
#[tokio::test]
async fn a_viewer_cannot_add_a_template_to_a_folder() {
    let (app, ip, boss, vic, _) = shared_doc().await;
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=boss&name=Plans", &boss, &[], vec![]).await.status, 201);
    let g = post(&app, &ip, "/api/folders/sharing?path=boss/Plans", &boss, json!({"people": {VIC: "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let uri = "/api/templates/cv?folder=boss/Plans";
    assert_eq!(send(&app, &ip, "POST", uri, &vic, &[], vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "POST", uri, "", &[], vec![]).await.status, 401);
    let made = send(&app, &ip, "POST", uri, &boss, &[], vec![]).await;
    assert!(made.status < 300, "positive control: the owner may: {} {:?}", made.status, made.json);
}

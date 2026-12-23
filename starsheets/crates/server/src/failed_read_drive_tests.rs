//! Card 514, fourth round: into a shared drive the shares and links end. One failed look, whichever
//! it is, leaves no moved file shared and no id behind.

use serde_json::{Value, json};
use std::path::PathBuf;

use crate::failed_read_moves_tests::{W, enc, ok, world};
use crate::tests::{cookie_of, post, send};

/// Every look at this server's ids reads the disk until this goes.
pub(crate) struct Unkept([PathBuf; 2]);

impl Unkept {
    pub(crate) fn new(w: &W) -> Self {
        let paths = ["index.json", "folders.json"].map(|n| w.app.store.meta().join(n));
        crate::store::UNKEPT.lock().unwrap().extend(paths.clone());
        Self(paths)
    }
}

impl Drop for Unkept {
    fn drop(&mut self) {
        let mut unkept = crate::store::UNKEPT.lock().unwrap_or_else(|e| e.into_inner());
        unkept.retain(|p| !self.0.contains(p));
    }
}

async fn drive(w: &W) -> String {
    let made = post(&w.app, &w.ip, "/api/drives", &w.boss, json!({"name": "Team"})).await;
    ok(&made, "drive");
    format!("+{}", made.json["id"].as_str().unwrap())
}

/// A new file of the owner's at the top of their space, shared with bea and by a public link.
async fn shared_file(w: &W, name: &str) -> String {
    let r = send(&w.app, &w.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=boss"), &w.boss, &[], b"s\n".to_vec()).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let share = json!({"people": {"bea": "view"}, "public": {"on": true}});
    ok(&post(&w.app, &w.ip, &format!("/api/files/{id}/sharing"), &w.boss, share).await, "share");
    assert_eq!(shared(w, &id), (true, true), "set-up");
    id
}

/// Whether the file is shared by name, and by a public link.
fn shared(w: &W, id: &str) -> (bool, bool) {
    (w.record("sharing.json")["files"].get(id).is_some(), w.record("publiclinks.json").values().any(|v| v["file"] == id))
}

/// Where the file's id says it is; a file is there.
fn place(w: &W, id: &str) -> String {
    let at = w.record("index.json").get(id).and_then(Value::as_str).unwrap_or("gone").to_string();
    assert!(w.app.store.full(&at).is_file(), "{id}: no file at {at}");
    at
}

#[tokio::test]
async fn a_failed_look_never_leaves_a_moved_file_shared_or_its_id_behind() {
    let w = world().await;
    let to = drive(&w).await;
    let _unkept = Unkept::new(&w);
    for (f, name) in ["index.json", "folders.json", "sharing.json", "publiclinks.json"].iter().enumerate() {
        for n in 0.. {
            assert!(n < 200, "more than 200 reads of {name}");
            let id = shared_file(&w, &format!("s{f}-{n}.csv")).await;
            let call = format!("/api/files/{id}/move?folder={}", enc(&to));
            w.arm(name, n);
            let got = w.call("POST", &call, &w.boss).await;
            let fired = w.fired(name);
            if got.status >= 300 {
                assert!(fired, "{}", got.json);
                assert!(place(&w, &id).starts_with("boss/"), "read {n} of {name}: refused, but moved: {}", got.json);
                assert_eq!(shared(&w, &id), (true, true), "read {n} of {name}: refused, its sharing stays");
                ok(&w.call("POST", &call, &w.boss).await, "the next try");
            }
            assert!(place(&w, &id).starts_with(&to));
            assert_eq!(shared(&w, &id), (false, false), "read {n} of {name}: still shared in the drive");
            if !fired {
                assert!(n > 0, "{name} is read");
                break;
            }
        }
    }
}

/// Moves `ids` as one job and waits for its end: the state and the message.
async fn batch(w: &W, to: &str, ids: &[String]) -> Option<(String, String)> {
    let got = post(&w.app, &w.ip, "/api/files/batch", &w.boss, json!({"op": "move", "folder": to, "ids": ids})).await;
    let job = got.json["job"].as_str()?.to_string();
    for _ in 0..800 {
        let s = w.call("GET", &format!("/api/files/batch/{job}"), &w.boss).await;
        if s.status == 200 && s.json["state"] != "running" {
            return Some((s.json["state"].as_str().unwrap().into(), s.json.to_string()));
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the job never ends");
}

#[tokio::test]
async fn a_failed_look_never_leaves_a_batch_shared_or_its_ids_behind() {
    let w = world().await;
    let to = drive(&w).await;
    let _unkept = Unkept::new(&w);
    for (f, name) in ["index.json", "sharing.json", "publiclinks.json"].iter().enumerate() {
        for n in 0.. {
            assert!(n < 200, "more than 200 reads of {name}");
            let mut ids = Vec::new();
            for k in 0..3 {
                ids.push(shared_file(&w, &format!("b{f}-{n}-{k}.csv")).await);
            }
            w.arm(name, n);
            let end = batch(&w, &to, &ids).await;
            let fired = w.fired(name);
            for id in &ids {
                let moved = place(&w, id).starts_with(&to);
                assert_eq!(shared(&w, id), (!moved, !moved), "read {n} of {name}: moved {moved} ({end:?})");
                assert!(moved || fired, "{end:?}");
            }
            if !fired {
                assert!(n > 0 && end.unwrap().0 == "done", "{name} is read");
                break;
            }
        }
    }
}

/// The shares can't be written: the files have moved with their ids, every link ends all the same,
/// and the person is told what happened. The other way round too.
#[tokio::test]
async fn a_batch_that_cannot_end_the_shares_does_the_rest_and_says_so() {
    let w = world().await;
    let to = drive(&w).await;
    for (k, name) in ["sharing.json", "publiclinks.json", "index.json"].iter().enumerate() {
        let mut ids = Vec::new();
        for n in 0..3 {
            ids.push(shared_file(&w, &format!("w{k}-{n}.csv")).await);
        }
        w.block(name);
        let (state, said) = batch(&w, &to, &ids).await.unwrap();
        w.unblock(name);
        assert_eq!(state, "failed", "{said}");
        assert!(said.contains("Check who they are shared with"), "{said}");
        for id in &ids {
            let (by_name, link) = shared(&w, id);
            assert_eq!((by_name, link), (*name == "sharing.json", *name == "publiclinks.json"), "{name}");
            assert!(*name == "index.json" || place(&w, id).starts_with(&to));
        }
    }
}

/// Somebody's shares can't be taken off once their account is gone: their folder still goes to the
/// owner, so a new account with that name finds nothing of theirs there.
#[tokio::test]
async fn a_removed_accounts_folder_never_waits_for_the_next_one() {
    let w = world().await;
    let file = crate::failed_read_moves_tests::person(&w, "pat").await;
    w.block("sharing.json");
    let got = w.call("DELETE", "/api/users?username=pat", &w.boss).await;
    w.unblock("sharing.json");
    assert!(got.status >= 300 && got.json.to_string().contains("The account is removed, but"), "{}", got.json);
    assert!(place(&w, &file).starts_with("boss/Removed"));
    assert!(!w.app.store.full("pat").exists());
}

/// The desktop apps can't be signed out after a new password: the rest is, and this tab stays in.
#[tokio::test]
async fn a_new_password_keeps_this_tab_signed_in_whatever_fails() {
    let w = world().await;
    let login = json!({"username": "bea", "password": "longpassword"});
    let bea = cookie_of(&post(&w.app, &w.ip, "/api/login", "", login.clone()).await);
    let other = cookie_of(&post(&w.app, &w.ip, "/api/login", "", login).await);
    crate::devices::new_token(&w.app.store, "bea", "Laptop", false).unwrap();
    w.block("devices.json");
    let new = json!({"password": "anotherpassword", "current_password": "longpassword"});
    let got = post(&w.app, &w.ip, "/api/me", &bea, new).await;
    w.unblock("devices.json");
    assert!(got.status >= 300 && got.json.to_string().contains("signed out"), "{}", got.json);
    let now = cookie_of(&got);
    assert_eq!(w.call("GET", "/api/files", &now).await.status, 200, "this tab");
    for old in [&bea, &other] {
        assert_eq!(w.call("GET", "/api/files", old).await.status, 401, "the others");
    }
}

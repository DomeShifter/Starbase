//! Card 694 through the real router: what the owner is told before an account goes, whose account
//! goes, who gets what, and which public links end.

use serde_json::{Value, json};

use crate::failed_read_moves_tests::{W, enc, ok, world};
use crate::tests::{Got, cookie_of, post, send};
use crate::{auth, notes, removal, spaces};

async fn sign_in(w: &W, who: &str) -> String {
    cookie_of(&post(&w.app, &w.ip, "/api/login", "", json!({"username": who, "password": "longpassword"})).await)
}

async fn upload(w: &W, who: &str, name: &str) -> String {
    let r = send(&w.app, &w.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=ann"), who, &[], b"a\n".to_vec()).await;
    ok(&r, "upload");
    r.json["id"].as_str().unwrap().to_string()
}

async fn link(w: &W, who: &str, id: &str, expires: &str) -> String {
    let g = post(&w.app, &w.ip, &format!("/api/files/{id}/sharing"), who, json!({"public": {"on": true, "expires": expires}})).await;
    ok(&g, "a public link");
    g.json["public"]["token"].as_str().unwrap().to_string()
}

/// What a visitor without an account gets at the address.
async fn visit(w: &W, token: &str) -> u16 {
    w.call("GET", &format!("/api/public/{token}/download"), "").await.status
}

async fn look(w: &W, who: &str, cookie: &str) -> Got {
    w.call("GET", &format!("/api/users/removal?username={who}"), cookie).await
}

/// Where her notebooks are kept (made with the first one).
fn notebooks(w: &W) -> std::path::PathBuf {
    w.app.store.root.join("ann").join(notes::DIR)
}

fn make_owner(w: &W, who: &str, owner: bool) {
    crate::lockstat::as_request(|| {
        let mut all = auth::load(&w.app.store);
        let u = all.iter_mut().find(|u| u["username"] == who).unwrap();
        u.insert("owner".into(), json!(owner));
        auth::save(&w.app.store, &all).unwrap();
    });
}

fn there(w: &W, who: &str) -> bool {
    crate::lockstat::as_request(|| auth::users(&w.app.store).iter().any(|u| u.username == who))
}

/// `end` closes the addresses of what is in their folder and in their Bin. `keep`, and an older
/// page that says nothing, leave them open.
#[tokio::test]
async fn ending_links_covers_the_folder_and_the_bin() {
    for (links, open) in [("&links=end", false), ("&links=keep", true), ("", true)] {
        let w = world().await;
        let ann = sign_in(&w, "ann").await;
        let binned = upload(&w, &ann, "old.csv").await;
        let (kept, old) = (link(&w, &ann, &w.file, "").await, link(&w, &ann, &binned, "").await);
        assert_eq!((visit(&w, &kept).await, visit(&w, &old).await), (200, 200), "both open before");
        ok(&w.call("DELETE", &format!("/api/files/{binned}"), &ann).await, "to the Bin");

        let r = w.call("DELETE", &format!("/api/users?username=ann{links}"), &w.boss).await;
        ok(&r, "removed");
        assert_eq!(r.json["folder"], "boss/Removed – ann");
        assert_eq!(visit(&w, &kept).await == 200, open, "{links:?}: the file in her folder");

        let name = w.record("bin.json").into_iter().find(|(_, r)| r["files"][""] == *binned).expect("in the owner's Bin").0;
        let name = name.strip_prefix("boss/").unwrap();
        ok(&w.call("POST", &format!("/api/bin/restore?name={}", enc(name)), &w.boss).await, "put back");
        assert_eq!(w.record("index.json").get(&binned), Some(&json!("boss/Removed – ann/old.csv")), "with its old id");
        assert_eq!(visit(&w, &old).await == 200, open, "{links:?}: the file put back from the Bin");
    }
}

/// Another account under the shown name, or a word the server doesn't know: nothing changes.
#[tokio::test]
async fn only_the_account_that_was_shown_is_removed() {
    let w = world().await;
    let shown = look(&w, "ann", &w.boss).await.json["id"].as_str().expect("an id").to_string();
    let before = w.picture();
    let r = w.call("DELETE", "/api/users?username=ann&id=another&links=end", &w.boss).await;
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(removal::SOMEBODY_ELSE)), "{}", r.json);
    assert_eq!(w.call("DELETE", &format!("/api/users?username=ann&id={shown}&links=all"), &w.boss).await.status, 400);
    assert!(before == w.picture(), "nothing changed");
    ok(&w.call("DELETE", &format!("/api/users?username=ann&id={shown}&links=end"), &w.boss).await, "the one shown");
    assert!(!there(&w, "ann"));
}

/// Two owners: the one who removes gets the files and notebooks; a drive with nobody left goes to
/// the first, and the question before says so.
#[tokio::test]
async fn what_they_had_goes_to_the_owner_who_removes_them() {
    let w = world().await;
    make_owner(&w, "bea", true);
    let (ann, bea) = (sign_in(&w, "ann").await, sign_in(&w, "bea").await);
    ok(&post(&w.app, &w.ip, "/api/notes", &ann, json!({"name": "Diary"})).await, "a notebook");
    let drive = post(&w.app, &w.ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    ok(&drive, "a drive");
    let drive = format!("+{}", drive.json["id"].as_str().unwrap());
    let said = look(&w, "ann", &bea).await.json;
    assert_eq!((&said["drives"], &said["drives_left"]), (&json!(1), &json!({"names": ["Team"], "to": "boss", "to_name": "Boss"})), "{said}");

    let r = w.call("DELETE", "/api/users?username=ann", &bea).await;
    ok(&r, "removed");
    assert_eq!(r.json["folder"], "bea/Removed – ann");
    assert_eq!((&r.json["notebooks"], &r.json["albums"], &r.json["drives_left"], &r.json["bin_to"]), (&json!(1), &json!(0), &json!(1), &json!([])));
    assert_eq!(r.json["drives_to"], json!({"username": "boss", "name": "Boss"}), "who has the drive now");
    assert!(w.app.store.full("bea/Removed – ann/Trip/a.csv").is_file());
    let names = |g: Got| g.json.to_string();
    assert!(names(w.call("GET", "/api/notes", &bea).await).contains("Diary (from ann)"));
    assert!(!names(w.call("GET", "/api/notes", &w.boss).await).contains("Diary"));
    let role = |who: &str| crate::lockstat::as_request(|| crate::drives::has_member(&w.app.store, &drive, who).unwrap());
    assert_eq!((role("boss"), role("bea")), (true, false), "the drive is the first owner's");
}

/// A folder of the server that is still attached stops it with words that help: doing what they say lets it through.
#[tokio::test]
async fn an_attached_server_folder_is_said() {
    let w = world().await;
    crate::lockstat::as_request(|| {
        let mut all = auth::load(&w.app.store);
        all.iter_mut().find(|u| u["username"] == "ann").unwrap().insert("name".into(), json!("Ann Lee"));
        auth::save(&w.app.store, &all).unwrap();
    });
    let folder = w.app.store.full("ann/starbase-mounts");
    std::fs::create_dir_all(folder.join("Work")).unwrap();
    let before = w.picture();
    let words = "A server folder is still connected inside Ann Lee's folder. Take it out of the server's Docker settings, then delete the \
                 folder “starbase-mounts” in Ann Lee's folder on the server (only empty folders may be left in it) and try again.";
    assert_eq!(look(&w, "ann", &w.boss).await.json["why"], words);
    let r = w.call("DELETE", "/api/users?username=ann", &w.boss).await;
    assert_eq!((r.status, &r.json["error"]), (400, &json!(words)));
    assert!(before == w.picture(), "nothing changed");
    std::fs::remove_dir_all(&folder).unwrap();
    ok(&w.call("DELETE", "/api/users?username=ann", &w.boss).await, "as it says");
}

/// Only an owner removes, as the accounts are at that moment.
#[tokio::test]
async fn only_an_owner_removes() {
    let w = world().await;
    let before = w.picture();
    let ask = removal::Ask { by: "bea", id: None, end_links: true };
    let gone = |w: &W| crate::lockstat::as_request(|| spaces::remove(&w.app.store, "ann", &ask)).map(|away| away.folder);
    assert_eq!(gone(&w), Err((403, removal::NOT_OWNER.to_string())));
    assert!(before == w.picture(), "nothing changed");
    make_owner(&w, "bea", true);
    assert_eq!(gone(&w), Ok(Some("bea/Removed – ann".to_string())), "as an owner it works");
}

/// The account can't be saved, or the links can't: she is still there, and so are her links.
#[tokio::test]
async fn a_removal_that_fails_leaves_the_links_as_they_were() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let token = link(&w, &ann, &w.file, "").await;
    let links = w.record("publiclinks.json");
    for file in ["users.json", "publiclinks.json"] {
        w.block(file);
        let r = w.call("DELETE", "/api/users?username=ann&links=end", &w.boss).await;
        w.unblock(file);
        assert_eq!(r.status, 400, "{file}: {}", r.json);
        assert!(there(&w, "ann") && w.app.store.full("ann/Trip/a.csv").is_file(), "{file}: she is still there");
        assert_eq!((visit(&w, &token).await, w.record("publiclinks.json")), (200, links.clone()), "{file}: her link too");
    }
    ok(&w.call("DELETE", "/api/users?username=ann&links=end", &w.boss).await, "the next try works");
    assert_ne!(visit(&w, &token).await, 200);
}

/// The counts, for owners only, and asking changes nothing.
#[tokio::test]
async fn an_owner_is_told_what_a_removal_does() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let none = look(&w, "ann", &w.boss).await;
    assert_eq!((none.status, &none.json["notebooks"], &none.json["links"], &none.json["drives"]), (200, &json!(0), &json!(0), &json!(0)));
    assert!(!notebooks(&w).exists(), "asking makes no folder");

    let (binned, over) = (upload(&w, &ann, "old.csv").await, upload(&w, &ann, "over.csv").await);
    link(&w, &ann, &w.file, "").await;
    let in_bin = link(&w, &ann, &binned, "2999-01-31").await;
    link(&w, &ann, &over, "2001-01-31").await;
    ok(&w.call("DELETE", &format!("/api/files/{binned}"), &ann).await, "to the Bin");
    ok(&post(&w.app, &w.ip, "/api/notes", &ann, json!({"name": "Diary"})).await, "a notebook");
    assert!(notebooks(&w).is_dir(), "that is where they are kept");
    let before = w.picture();
    let v = look(&w, "ann", &w.boss).await.json;
    assert_eq!((&v["username"], &v["name"], v.get("why")), (&json!("ann"), &json!("ann"), None), "{v}");
    let links = (&v["links"], &v["links_in_bin"]);
    assert_eq!(
        (&v["notebooks"], links),
        (&json!(1), (&json!(1), &json!(1))),
        "the one in the Bin opens nothing now; the one that ran out is neither: {v}"
    );
    assert_ne!(visit(&w, &in_bin).await, 200, "that is what a visitor sees too");
    assert!(before == w.picture(), "asking changes nothing");

    assert_eq!(look(&w, "ann", &sign_in(&w, "bea").await).await.status, 403, "a member");
    assert_eq!(look(&w, "ann", "").await.status, 403, "nobody signed in");
    assert_eq!(look(&w, "nobody", &w.boss).await.status, 404);
    make_owner(&w, "bea", true);
    for who in ["boss", "bea"] {
        let v = look(&w, who, &w.boss).await.json;
        assert!(v["why"].as_str().is_some_and(|w| !w.is_empty()) && v.get("links").is_none(), "{who} can't be removed: {v}");
    }
}

/// A list that is there but damaged is said, in the answer and in the removal. The account stays,
/// and so does the damaged file.
#[tokio::test]
async fn a_damaged_list_is_said() {
    let w = world().await;
    let ann = sign_in(&w, "ann").await;
    let token = link(&w, &ann, &w.file, "").await;
    ok(&w.call("DELETE", &format!("/api/files/{}", upload(&w, &ann, "old.csv").await), &ann).await, "to the Bin");
    for name in ["index.json", "bin.json", "publiclinks.json"] {
        let path = w.app.store.meta().join(name);
        crate::lockstat::as_request(|| w.app.store.save_json(&path, &Value::Object(w.app.store.load_json(&path))).unwrap());
        let whole = std::fs::read(&path).unwrap();
        for damaged in [&b"{\"cut"[..], b""] {
            std::fs::write(&path, damaged).unwrap();
            crate::store::forget_kept(&path);
            let g = look(&w, "ann", &w.boss).await;
            let help = |g: &Got| g.json["error"].as_str().is_some_and(|e| e.contains(name) && e.contains("good copy"));
            assert!(g.status == 503 && g.json.get("links").is_none() && help(&g), "{name}: {} {}", g.status, g.json);
            let r = w.call("DELETE", "/api/users?username=ann&links=end", &w.boss).await;
            assert!(r.status == 400 && help(&r), "{name}: {} {}", r.status, r.json);
            assert!(there(&w, "ann") && w.app.store.full("ann/Trip/a.csv").is_file(), "{name}: she is still there");
            assert_eq!(std::fs::read(&path).unwrap(), damaged, "{name}: not written over");
        }
        std::fs::write(&path, whole).unwrap();
        crate::store::forget_kept(&path);
    }
    assert_eq!(visit(&w, &token).await, 200, "her link still works");
    ok(&w.call("DELETE", "/api/users?username=ann&links=end", &w.boss).await, "and it works");
    assert_ne!(visit(&w, &token).await, 200);
}

/// The address for a new password takes a new password only.
#[tokio::test]
async fn the_address_for_a_new_password_takes_only_that() {
    let w = world().await;
    let before = w.picture();
    assert_eq!(w.call("DELETE", "/api/users/password?username=ann", &w.boss).await.status, 404);
    assert!(there(&w, "ann") && before == w.picture(), "nothing changed");
}

/// What can't be read is said so, never counted as none.
#[tokio::test]
async fn an_unreadable_list_gives_no_counts() {
    let w = world().await;
    let refused = |g: Got, what: &str| assert!(g.status == 503 && g.json.get("links").is_none(), "{what}: {} {}", g.status, g.json);
    for name in ["index.json", "bin.json", "publiclinks.json"] {
        // The file is there: one that isn't would rightly be none.
        crate::lockstat::as_request(|| {
            let path = w.app.store.meta().join(name);
            w.app.store.save_json(&path, &Value::Object(w.app.store.load_json(&path))).unwrap();
        });
        w.arm(name, 0);
        let g = look(&w, "ann", &w.boss).await;
        assert!(w.fired(name), "{name} was read");
        refused(g, name);
    }
    assert_eq!(look(&w, "ann", &w.boss).await.status, 200, "readable again");
    std::fs::write(notebooks(&w), "not a folder").unwrap();
    refused(look(&w, "ann", &w.boss).await, "her notebooks");
    std::fs::remove_file(notebooks(&w)).unwrap();
    std::fs::write(w.app.store.meta().join("retired.json"), "[broken").unwrap();
    refused(look(&w, "ann", &w.boss).await, "retired.json");
}

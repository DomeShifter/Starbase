//! Card 639: Make a copy from a page that doesn't show the newest version. The copy is of the file as it is saved now,
//! and the answer says so.
use crate::Shared;
use crate::store::job_test::{pause_next, resume_job};
use crate::tests::{Got, cookie_of, owned, post, send};
use serde_json::json;

struct Two {
    app: Shared,
    ip: String,
    ann: String,
    vic: String,
}

/// Two ordinary accounts: the server's owner lists everybody's files, so would see vic's copy too.
async fn two() -> Two {
    let (app, ip, boss) = owned().await;
    let mut who = Vec::new();
    for name in ["ann", "vic"] {
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": "longpassword1"})).await;
        assert!(g.status < 300, "{} {}", g.status, g.json);
        who.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": "longpassword1"})).await));
    }
    let vic = who.pop().filter(|c| !c.is_empty()).unwrap();
    let ann = who.pop().filter(|c| !c.is_empty()).unwrap();
    Two { app, ip, ann, vic }
}

impl Two {
    async fn ask(&self, who: &str, method: &str, uri: &str, extra: &[(&str, &str)], body: &[u8]) -> Got {
        send(&self.app, &self.ip, method, uri, who, extra, body.to_vec()).await
    }

    /// A file of the owner's that vic may look at.
    async fn shared(&self, name: &str, body: &[u8]) -> String {
        let g = self.ask(&self.ann, "POST", &format!("/api/files?name={name}&as_is=1"), &[], body).await;
        let id = g.json["id"].as_str().unwrap_or_else(|| panic!("{} {}", g.status, g.json)).to_string();
        self.share(&id, json!({"vic": "view"})).await;
        id
    }

    async fn share(&self, id: &str, people: serde_json::Value) {
        let g = post(&self.app, &self.ip, &format!("/api/files/{id}/sharing"), &self.ann, json!({"people": people})).await;
        assert!(g.status < 300, "{} {}", g.status, g.json);
    }

    async fn version(&self, id: &str) -> String {
        let g = self.ask(&self.ann, "GET", &format!("/api/files/{id}"), &[], b"").await;
        g.headers["etag"].to_str().unwrap().trim_matches('"').to_string()
    }

    async fn copy(&self, who: &str, id: &str, shown: Option<&str>, more: &str) -> Got {
        let head: Vec<(&str, &str)> = shown.map(|v| ("if-match", v)).into_iter().collect();
        self.ask(who, "POST", &format!("/api/files/{id}/copy{more}"), &head, b"").await
    }

    /// Waits until ann's big copy `job` is `state`; the long limit is only for one that hangs.
    async fn until(&self, job: &str, state: &str) {
        for _ in 0..6000 {
            if self.ask(&self.ann, "GET", &format!("/api/transfers/{job}"), &[], b"").await.json["state"] == state {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the copy is never {state}");
    }

    /// Every file `who` sees: its folder and name.
    async fn files(&self, who: &str) -> Vec<String> {
        let g = self.ask(who, "GET", "/api/files", &[], b"").await;
        let text = |f: &serde_json::Value, key: &str| f[key].as_str().unwrap_or("?").to_string();
        g.json["files"].as_array().unwrap().iter().map(|f| format!("{}/{}", text(f, "folder"), text(f, "name"))).collect()
    }
}

#[tokio::test]
async fn a_viewer_hears_that_the_copy_is_newer_than_the_page() {
    let t = two().await;
    let id = t.shared("notes.txt", b"first").await;
    let shown = t.version(&id).await;
    for same in [Some(shown.as_str()), None, Some(""), Some("*")] {
        let g = t.copy(&t.vic, &id, same, "").await;
        assert_eq!((g.status, g.json.get("newer")), (200, None), "{same:?}: {}", g.json);
    }
    let g = t.ask(&t.ann, "PUT", &format!("/api/files/{id}"), &[("if-match", &shown)], b"second, longer").await;
    assert!(g.status < 300, "{} {}", g.status, g.json);
    let g = t.copy(&t.vic, &id, Some(&shown), "").await;
    assert_eq!((g.status, &g.json["newer"]), (200, &json!(true)), "{}", g.json);
    let made = g.json["id"].as_str().unwrap().to_string();
    assert_eq!(t.ask(&t.vic, "GET", &format!("/api/files/{made}"), &[], b"").await.bytes, b"second, longer", "the newest saved version");
    // A page that didn't say its version, as Docs' doesn't, hears nothing new.
    assert_eq!(t.copy(&t.vic, &id, None, "").await.json.get("newer"), None);
}

#[tokio::test]
async fn a_viewers_copy_is_their_own_and_goes_nowhere_else() {
    let t = two().await;
    let id = t.shared("plan.txt", b"plan").await;
    let shown = t.version(&id).await;
    let anns = t.files(&t.ann).await;
    let g = t.copy(&t.vic, &id, Some(&shown), "").await;
    let made = g.json["id"].as_str().unwrap_or_else(|| panic!("{} {}", g.status, g.json)).to_string();
    assert_eq!(t.files(&t.ann).await, anns, "nothing new among the owner's files");
    let g = t.ask(&t.vic, "PUT", &format!("/api/files/{made}"), &[("if-match", "*")], b"mine").await;
    assert!(g.status < 300, "vic may change it: {} {}", g.status, g.json);
    // Somebody else's folder, named outright.
    let vics = t.files(&t.vic).await;
    let g = t.copy(&t.vic, &id, Some(&shown), "?folder=ann").await;
    assert_eq!(g.status, 403, "{}", g.json);
    assert_eq!((t.files(&t.ann).await, t.files(&t.vic).await), (anns.clone(), vics), "nothing made");
    // No longer shared.
    t.share(&id, json!({"vic": "remove"})).await;
    let g = t.copy(&t.vic, &id, Some(&shown), "").await;
    assert_eq!((g.status, g.json.get("newer")), (403, None), "{}", g.json);
    assert_eq!(t.files(&t.ann).await, anns);
}

/// Over 64 MB the copying goes on after the answer. Until it is done the file can't be copied again or saved,
/// and the refusal says "copied": nothing is being moved.
#[tokio::test]
async fn the_answer_for_a_big_file_says_it_too() {
    let t = two().await;
    let id = t.shared("huge.bin", b"small").await;
    let shown = t.version(&id).await;
    let path = t.app.store.path_of(&id).unwrap().unwrap();
    std::fs::OpenOptions::new().write(true).open(t.app.store.full(&path)).unwrap().set_len((64 << 20) + 1).unwrap();
    pause_next(&t.app.store);
    let g = t.copy(&t.ann, &id, Some(&shown), "").await;
    assert_eq!((g.status, &g.json["moving"], &g.json["newer"]), (200, &json!(true), &json!(true)), "{}", g.json);
    let job = g.json["job"].as_str().unwrap().to_string();
    t.until(&job, "copying").await;
    let busy = json!("\u{201c}huge.bin\u{201d} is being copied. Try again when it has finished.");
    let again = t.copy(&t.ann, &id, None, "").await;
    let saved = t.ask(&t.ann, "PUT", &format!("/api/files/{id}"), &[("if-match", "*")], b"new").await;
    for g in [again, saved] {
        assert_eq!((g.status, &g.json["error"]), (409, &busy), "{}", g.json);
    }
    // With nobody to word it for (or somebody who may not see the file) the name stays out.
    let safe = t.app.store.being_moved(&path);
    assert_eq!(safe.as_deref(), Some(crate::place::SOMETHING_COPIED));
    resume_job(&job);
    t.until(&job, "done").await;
    let now = t.version(&id).await;
    let g = t.copy(&t.ann, &id, Some(&now), "").await;
    assert_eq!((g.status, &g.json["moving"], g.json.get("newer")), (200, &json!(true), None), "{}", g.json);
}

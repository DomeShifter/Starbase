//! Card 639: Make a copy from a page that doesn't show the newest version. The copy is of the file as it is saved now,
//! and the answer says so.
use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};
use serde_json::json;

struct Two {
    app: Shared,
    ip: String,
    boss: String,
    vic: String,
}

async fn two() -> Two {
    let (app, ip, boss) = owned().await;
    let g = post(&app, &ip, "/api/users", &boss, json!({"username": "vic", "name": "Vic", "password": "vicpassword1"})).await;
    assert!(g.status < 300, "{} {}", g.status, g.json);
    let vic = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword1"})).await);
    assert!(!vic.is_empty());
    Two { app, ip, boss, vic }
}

impl Two {
    async fn ask(&self, who: &str, method: &str, uri: &str, extra: &[(&str, &str)], body: &[u8]) -> Got {
        send(&self.app, &self.ip, method, uri, who, extra, body.to_vec()).await
    }

    /// A file of the owner's that vic may look at.
    async fn shared(&self, name: &str, body: &[u8]) -> String {
        let g = self.ask(&self.boss, "POST", &format!("/api/files?name={name}&as_is=1"), &[], body).await;
        let id = g.json["id"].as_str().unwrap_or_else(|| panic!("{} {}", g.status, g.json)).to_string();
        self.share(&id, json!({"vic": "view"})).await;
        id
    }

    async fn share(&self, id: &str, people: serde_json::Value) {
        let g = post(&self.app, &self.ip, &format!("/api/files/{id}/sharing"), &self.boss, json!({"people": people})).await;
        assert!(g.status < 300, "{} {}", g.status, g.json);
    }

    async fn version(&self, id: &str) -> String {
        let g = self.ask(&self.boss, "GET", &format!("/api/files/{id}"), &[], b"").await;
        g.headers["etag"].to_str().unwrap().trim_matches('"').to_string()
    }

    async fn copy(&self, who: &str, id: &str, shown: Option<&str>, more: &str) -> Got {
        let head: Vec<(&str, &str)> = shown.map(|v| ("if-match", v)).into_iter().collect();
        self.ask(who, "POST", &format!("/api/files/{id}/copy{more}"), &head, b"").await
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
    let g = t.ask(&t.boss, "PUT", &format!("/api/files/{id}"), &[("if-match", &shown)], b"second, longer").await;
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
    let bosses = t.files(&t.boss).await;
    let g = t.copy(&t.vic, &id, Some(&shown), "").await;
    let made = g.json["id"].as_str().unwrap_or_else(|| panic!("{} {}", g.status, g.json)).to_string();
    assert_eq!(t.files(&t.boss).await, bosses, "nothing new among the owner's files");
    let g = t.ask(&t.vic, "PUT", &format!("/api/files/{made}"), &[("if-match", "*")], b"mine").await;
    assert!(g.status < 300, "vic may change it: {} {}", g.status, g.json);
    // Somebody else's folder, named outright.
    let vics = t.files(&t.vic).await;
    let g = t.copy(&t.vic, &id, Some(&shown), "?folder=boss").await;
    assert_eq!(g.status, 403, "{}", g.json);
    assert_eq!((t.files(&t.boss).await, t.files(&t.vic).await), (bosses, vics), "nothing made");
    // No longer shared.
    t.share(&id, json!({"vic": "remove"})).await;
    let g = t.copy(&t.vic, &id, Some(&shown), "").await;
    assert_eq!((g.status, g.json.get("newer")), (404, None), "{}", g.json);
    assert_eq!(t.files(&t.boss).await, bosses);
}

/// Over 64 MB the copying goes on after the answer.
#[tokio::test]
async fn the_answer_for_a_big_file_says_it_too() {
    let t = two().await;
    let id = t.shared("huge.bin", b"small").await;
    let shown = t.version(&id).await;
    let path = t.app.store.path_of(&id).unwrap().unwrap();
    std::fs::OpenOptions::new().write(true).open(t.app.store.full(&path)).unwrap().set_len((64 << 20) + 1).unwrap();
    let g = t.copy(&t.boss, &id, Some(&shown), "").await;
    assert_eq!((g.status, &g.json["moving"], &g.json["newer"]), (200, &json!(true), &json!(true)), "{}", g.json);
    let now = t.version(&id).await;
    let g = t.copy(&t.boss, &id, Some(&now), "").await;
    assert_eq!((g.status, &g.json["moving"], g.json.get("newer")), (200, &json!(true), None), "{}", g.json);
}

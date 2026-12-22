//! Card 407: the name of a folder in a shared drive never reaches someone who isn't in the drive.
//! ann shares `ann/Box` with bob and starts moving it into a drive folder named `ZZDRIVEPLANS`;
//! while it moves, after it landed, and after it came back out, bob and the server's owner (in
//! the drive neither) ask every route there is, and no answer (body or header) names that folder
//! or the drive's `+<id>`. The people who ARE in the drive read it exactly as before.

use serde_json::{Value, json};

use super::*;
use crate::store::job_test::{move_as_job, pause_next, resume_job, wait_job, wait_job_copying};
use crate::tests::{Got, cookie_of, fresh_user, owned_as, post, send};

const SECRET: &str = "ZZDRIVEPLANS";

// Card 407 slice 2: the server's owner, on the replies the review of slice 1 named.
#[path = "drives_owner_tests.rs"]
mod owner;

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

struct World {
    app: Shared,
    ip: String,
    boss: String,
    ann: String,
    bob: String,
    cy: String,
    eve: String,
    /// The drive's id.
    drive: String,
    /// ann's file in `ann/Box` (shared with bob: Can edit) and the drive's own file.
    boxed: String,
    inside: String,
    /// The usernames of the two who ask every route, the server's owner and bob: made up for each
    /// test, since a sweep uses up tries the whole test process counts by username.
    boss_is: String,
    bob_is: String,
}

/// ann (Manager), cy (Viewer) and eve (Editor) in the drive; bob and the server owner in nothing.
/// `ann/Box` is shared with bob (edit) and cy (view).
async fn world() -> World {
    let (boss_is, bob_is) = (fresh_user("boss"), fresh_user("bob"));
    let (app, ip, boss) = owned_as(&boss_is).await;
    let mut cookies = Vec::new();
    for u in ["ann", &bob_is, "cy", "eve"] {
        let pw = format!("{u}{u}password1");
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await;
        assert_eq!(r.status, 200, "make {u}: {}", r.json);
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": pw})).await));
        assert_eq!(send(&app, &ip, "GET", "/api/files", cookies.last().unwrap(), &[], vec![]).await.status, 200, "{u}'s first list");
    }
    let [ann, bob, cy, eve] = <[String; 4]>::try_from(cookies).unwrap();
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    let drive = r.json["id"].as_str().unwrap_or_else(|| panic!("drive: {}", r.json)).to_string();
    let mut w = World { app, ip, boss, ann, bob, cy, eve, drive, boxed: String::new(), inside: String::new(), boss_is, bob_is };
    w.members(json!([["ann", "manager"], ["cy", "viewer"], ["eve", "editor"]])).await;
    for (at, name) in [("ann".to_string(), "Box"), (format!("+{}", w.drive), SECRET)] {
        let r = w.ask("POST", &format!("/api/folders?path={}&name={name}", enc(&at)), &w.ann, vec![]).await;
        assert!(r.status < 300, "folder {name}: {}", r.json);
    }
    w.boxed = w.upload("ann/Box", "Beach.csv").await;
    w.inside = w.upload(&w.plans(), "Inside.csv").await;
    let g = post(&w.app, &w.ip, "/api/folders/sharing?path=ann%2FBox", &w.ann, json!({"people": {w.bob_is.as_str(): "edit", "cy": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    w
}

impl World {
    async fn ask(&self, method: &str, uri: &str, who: &str, body: Vec<u8>) -> Got {
        let heads: &[(&str, &str)] = if body.is_empty() { &[] } else { &[("content-type", "application/json")] };
        send(&self.app, &self.ip, method, uri, who, heads, body).await
    }

    /// The drive folder's real path.
    fn plans(&self) -> String {
        format!("+{}/{SECRET}", self.drive)
    }

    async fn upload(&self, folder: &str, name: &str) -> String {
        let uri = format!("/api/files?name={name}&as_is=1&folder={}", enc(folder));
        let up = send(&self.app, &self.ip, "POST", &uri, &self.ann, &[], b"a,1\n".to_vec()).await;
        up.json["id"].as_str().unwrap_or_else(|| panic!("upload {name}: {}", up.json)).to_string()
    }

    async fn members(&self, members: Value) {
        let uri = format!("/api/drives/{}", self.drive);
        let version = self.ask("GET", &uri, &self.ann, vec![]).await.json["version"].clone();
        let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
        let r = self.ask("PUT", &format!("{uri}/members"), &self.ann, body).await;
        assert_eq!(r.status, 200, "members: {}", r.json);
    }

    fn user(&self, name: &str) -> auth::User {
        auth::users(&self.app.store).into_iter().find(|u| u.username == name).unwrap()
    }

    /// The first thing in `text` that names the drive folder or the drive, if any.
    fn named<'a>(&self, text: &'a str) -> Option<&'a str> {
        let marks = [SECRET.to_string(), format!("+{}", self.drive), format!("%2B{}", self.drive)];
        let k = marks.iter().filter_map(|m| text.find(m.as_str())).min()?;
        let from = (0..=k.saturating_sub(120)).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
        Some(&text[from..])
    }

    fn quiet(&self, r: &Got, what: &str) {
        let mut all = String::from_utf8_lossy(&r.bytes).to_string();
        for (k, v) in &r.headers {
            all.push_str(&format!("\n{k}: {}", String::from_utf8_lossy(v.as_bytes())));
        }
        if let Some(at) = self.named(&all) {
            panic!("{what} ({}) names the drive folder: ...{}", r.status, at.chars().take(400).collect::<String>());
        }
    }

    /// `ann/Box` on its way into the drive folder, held half way: the job.
    fn hold_the_move(&self) -> String {
        pause_next(&self.app.store);
        let job = move_as_job(&self.app.store, &format!("folders/move?path=ann/Box&to={}", self.plans()));
        wait_job_copying(&self.app.store, &job);
        // Started straight on the store: the HTTP layer never dropped the kept lists.
        crate::listcache::changed();
        job
    }

    fn land(&self, job: &str) {
        resume_job(job);
        wait_job(&self.app.store, job);
        crate::listcache::changed();
    }
}

/// The proved leak: a shared folder on its way into a drive. bob and the server's owner see that
/// it moves, not where to; ann and cy, who are in the drive, see the place as before.
#[tokio::test]
async fn a_move_into_a_drive_never_names_the_drive_folder_to_an_outsider() {
    let w = world().await;
    let job = w.hold_the_move();
    let list = async |who: &str| w.ask("GET", "/api/files", who, vec![]).await;
    let only = |r: &Got| -> (String, Value) {
        let m = r.json["moving"].as_object().unwrap_or_else(|| panic!("no moving: {}", r.json));
        assert_eq!(m.len(), 1, "one move runs: {m:?}");
        m.iter().next().map(|(k, v)| (k.clone(), v.clone())).unwrap()
    };
    let (ann, cy, bob, boss) = (list(&w.ann).await, list(&w.cy).await, list(&w.bob).await, list(&w.boss).await);
    assert_eq!(only(&ann), ("ann/Box".to_string(), json!(w.plans())), "ann (Manager) sees where it goes");
    let (key, to) = only(&cy);
    assert!(key.starts_with('~') && key.ends_with("/Box") && to == json!(w.plans()), "cy (Viewer) sees where it goes: {key} {to}");
    let (key, to) = only(&bob);
    assert!(key.starts_with('~') && key.ends_with("/Box"), "bob sees that his shared folder moves: {key}");
    assert_eq!(to, json!(""), "bob is not told where it goes");
    assert_eq!(only(&boss), ("ann/Box".to_string(), json!("")), "the server's owner is not in the drive either");
    for (r, who) in [(&bob, "bob's list"), (&boss, "the server owner's list")] {
        w.quiet(r, who);
    }
    w.land(&job);
}

/// Routes not asked as the server's owner: they change the server itself or start a download.
fn owner_skips(method: &str, check: &str) -> bool {
    method != "GET" && check == "admin"
}

/// Every route in the access table, for `who`: as it is, and with every path and id it could
/// take naming the drive folder. The number asked.
async fn sweep(w: &World, who: &str, cookie: &str, job: &str) -> usize {
    let (plans, inside, boxed) = (enc(&w.plans()), &w.inside, &w.boxed);
    let body = json!({
        "op": "move", "ids": [inside], "id": inside, "file": inside, "files": [inside], "keep": inside, "others": [inside],
        "items": [{"id": inside, "folder": w.plans()}], "folder": w.plans(), "path": w.plans(), "to": w.plans(), "folders": [w.plans()],
    });
    let mut asked = 0;
    for (method, pattern, check) in crate::access_sweep_tests::all_routes(&w.app, cookie) {
        // Signing out would end the sweep's own session.
        if pattern == "/api/logout" || (who == "the server's owner" && owner_skips(&method, &check)) {
            continue;
        }
        let uri = |file: &str| {
            pattern
                .replace("{file}", file)
                .replace("{drive}", &w.drive)
                .replace("{job}", job)
                .replace("{x}", "1")
                .replace("{token}", "nolink")
                .replace("{person}", "1")
                .replace("{album}", "a1")
                .replace("{notebook}", "n1")
                .replace("{upload}", "u1")
        };
        let mut asks = vec![
            uri(inside),
            format!("{}?folder={plans}&path={plans}&to={plans}&folders={plans}&files={inside}&q=zzdrive&name=New.csv", uri(inside)),
        ];
        // What bob may open himself is only read, so the held move stays as it is.
        if method == "GET" && pattern.contains("{file}") {
            asks.push(uri(boxed));
        }
        for url in asks {
            let b = if method == "GET" { vec![] } else { serde_json::to_vec(&body).unwrap() };
            let r = w.ask(&method, &url, cookie, b).await;
            w.quiet(&r, &format!("{who}: {method} {url}"));
            asked += 1;
        }
    }
    asked
}

/// The requests that name bob's own shared things while they move: refused or not, no name.
async fn own_things(w: &World, who: &str, cookie: &str, root: &str) {
    let (id, folder) = (&w.boxed, enc(root));
    let batch = |op: &str| json!({"op": op, "ids": [id], "items": [{"id": id, "folder": root}]});
    for (method, url, body) in [
        ("GET", "/api/files?q=Beach".to_string(), Value::Null),
        ("GET", "/api/content-search?q=Beach".to_string(), Value::Null),
        ("GET", format!("/api/find-path?path={folder}"), Value::Null),
        ("GET", format!("/api/zip?folders={folder}"), Value::Null),
        ("GET", format!("/api/zip?files={id}"), Value::Null),
        ("GET", format!("/api/folders/sharing?path={folder}"), Value::Null),
        ("POST", format!("/api/files/{id}/rename?name=Other.csv"), json!({})),
        ("POST", format!("/api/files/{id}/move?folder={folder}"), json!({})),
        ("PUT", format!("/api/files/{id}"), json!({})),
        ("DELETE", format!("/api/files/{id}"), Value::Null),
        ("POST", format!("/api/folders/rename?path={folder}&name=Other"), json!({})),
        ("POST", format!("/api/folders?path={folder}&name=Sub"), json!({})),
        ("DELETE", format!("/api/folders?path={folder}"), Value::Null),
        ("POST", "/api/files/batch".to_string(), batch("move")),
        ("POST", "/api/files/batch".to_string(), batch("bin")),
    ] {
        let b = if body.is_null() { vec![] } else { serde_json::to_vec(&body).unwrap() };
        let r = w.ask(method, &url, cookie, b).await;
        w.quiet(&r, &format!("{who}: {method} {url}"));
        if let Some(job) = r.json["job"].as_str() {
            for _ in 0..400 {
                let st = w.ask("GET", &format!("/api/files/batch/{job}"), cookie, vec![]).await;
                w.quiet(&st, &format!("{who}: the batch job"));
                if st.json["state"] != json!("running") {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }
    }
}

/// Every kind of answer, asked by people who are not in the drive.
#[tokio::test]
async fn sweep_no_route_names_a_drive_folder_to_an_outsider() {
    let w = world().await;
    let outsiders = [("bob", w.bob.as_str()), ("the server's owner", w.boss.as_str()), ("signed out", "")];
    let shown = w.ask("GET", "/api/files", &w.bob, vec![]).await;
    let root = shown.json["shared"]["folders"][0].as_str().unwrap_or_else(|| panic!("bob's share: {}", shown.json)).to_string();
    let job = w.hold_the_move();
    for (who, cookie) in outsiders {
        let asked = sweep(&w, who, cookie, &job).await;
        assert!(asked > 300, "{who} asked {asked} times");
    }
    own_things(&w, "bob, while it moves", &w.bob, &root).await;
    // Control: the move is still held, and the same reading finds the name for ann, who is in the drive.
    let hers = w.ask("GET", "/api/files", &w.ann, vec![]).await;
    assert_eq!(hers.json["moving"]["ann/Box"], json!(w.plans()), "the move ran through the whole sweep: {}", hers.json["moving"]);
    assert!(w.named(&String::from_utf8_lossy(&hers.bytes)).is_some(), "the check finds the name where it is");
    w.land(&job);
    for (who, cookie) in outsiders {
        sweep(&w, who, cookie, &job).await;
    }
    // Out of the drive again and shared again: its history went through the drive folder.
    let back = w.ask("POST", &format!("/api/folders/move?path={}&to=ann", enc(&format!("{}/Box", w.plans()))), &w.ann, b"{}".to_vec()).await;
    assert_eq!(back.status, 200, "back out: {}", back.json);
    for to in [w.plans(), "ann/Box".to_string()] {
        let r = w.ask("POST", &format!("/api/files/{}/move?folder={}", w.boxed, enc(&to)), &w.ann, b"{}".to_vec()).await;
        assert_eq!(r.status, 200, "ann moves the file to {to}: {}", r.json);
    }
    let g = post(&w.app, &w.ip, "/api/folders/sharing?path=ann%2FBox", &w.ann, json!({"people": {w.bob_is.as_str(): "edit"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let hers = w.ask("GET", &format!("/api/files/{}/activity", w.boxed), &w.ann, vec![]).await;
    assert!(w.named(&String::from_utf8_lossy(&hers.bytes)).is_some(), "control: ann's activity names the drive folder: {}", hers.json);
    let his = w.ask("GET", &format!("/api/files/{}/activity", w.boxed), &w.bob, vec![]).await;
    assert_eq!(his.status, 200, "bob reads the activity: {}", his.json);
    for (who, cookie) in outsiders {
        sweep(&w, who, cookie, &job).await;
    }
    let shown = w.ask("GET", "/api/files", &w.bob, vec![]).await;
    let root = shown.json["shared"]["folders"][0].as_str().unwrap_or_else(|| panic!("bob's share: {}", shown.json)).to_string();
    own_things(&w, "bob, afterwards", &w.bob, &root).await;
}

/// eve moves her own file into the drive folder as a member, then is taken out of the drive: what
/// her finished jobs answer no longer names the folder.
#[tokio::test]
async fn a_removed_members_old_jobs_stop_naming_the_drive_folder() {
    let w = world().await;
    let up = send(&w.app, &w.ip, "POST", "/api/files?name=Eve.csv&as_is=1&folder=eve", &w.eve, &[], b"e,1\n".to_vec()).await;
    let id = up.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", up.json)).to_string();
    let body = serde_json::to_vec(&json!({"op": "move", "items": [{"id": id, "folder": w.plans()}]})).unwrap();
    let r = w.ask("POST", "/api/files/batch?refused=%7B%7D", &w.eve, body).await;
    let job = r.json["job"].as_str().unwrap_or_else(|| panic!("no job: {}", r.json)).to_string();
    let url = format!("/api/files/batch/{job}");
    let mut done = Value::Null;
    for _ in 0..1000 {
        done = w.ask("GET", &url, &w.eve, vec![]).await.json;
        if done["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(w.named(&done.to_string()).is_some(), "control: a member's finished job names the folder: {done}");
    w.members(json!([["ann", "manager"], ["cy", "viewer"]])).await;
    for url in [url.as_str(), "/api/transfers", "/api/files", "/api/bin"] {
        w.quiet(&w.ask("GET", url, &w.eve, vec![]).await, &format!("eve, taken out of the drive: {url}"));
    }
}

/// An open file: ann, bob and the server's owner have it open when ann moves it into the drive
/// folder. ann's tab hears the new place; nothing the other two are sent names it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_open_file_moved_into_a_drive_names_nothing_to_the_others() {
    let w = world().await;
    let mut tabs: Vec<_> = ["ann", &w.bob_is, &w.boss_is]
        .into_iter()
        .map(|n| (n, crate::live::tests::join_as(&w.app, &w.boxed, n, n, Some(w.user(n)), true), String::new()))
        .collect();
    let r = w.ask("POST", &format!("/api/files/{}/move?folder={}", w.boxed, enc(&w.plans())), &w.ann, b"{}".to_vec()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let told = |t: &str| t.contains("moved") || t.contains("Moved") || t.contains("no_access") || t.contains("NoAccess") || t.contains("noaccess");
    while std::time::Instant::now() < end {
        for (_, tab, text) in &mut tabs {
            while let Ok(m) = tab.rx.try_recv() {
                text.push_str(&m);
                text.push('\n');
            }
        }
        if w.named(&tabs[0].2).is_some() && tabs.iter().all(|(_, _, t)| told(t)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(w.named(&tabs[0].2).is_some(), "control: ann's tab is told the new place: {}", tabs[0].2);
    for (who, _, text) in &tabs[1..] {
        assert!(told(text), "{who}'s tab is told something: {text}");
        assert!(w.named(text).is_none(), "{who}'s tab names the drive folder: {text}");
    }
}

/// The server's own words sent to an open file (a save that failed): a drive folder is named to
/// the people in the drive only, the server's owner included.
#[tokio::test]
async fn a_live_message_names_a_drive_folder_to_members_only() {
    let w = world().await;
    let text = format!("Couldn't save: {}/Beach.csv: disk full. See ann/Box/x", w.plans());
    let shown = |name: &str| crate::hidepath::shown_text(&w.app.store, Some(&w.user(name)), &text);
    assert_eq!(shown("ann"), text, "a Manager reads it as it is");
    assert_eq!(shown("eve"), format!("Couldn't save: {}/Beach.csv: disk full. See a folder outside the share", w.plans()), "an Editor");
    let boss = w.boss_is.as_str();
    for who in [w.bob_is.as_str(), boss] {
        assert!(w.named(&shown(who)).is_none(), "{who} reads: {}", shown(who));
    }
    assert!(shown(boss).ends_with("ann/Box/x"), "nothing else changes for the server's owner: {}", shown(boss));
    // Taken into the drive, the server's owner reads the folder like every member.
    w.members(json!([["ann", "manager"], [boss, "viewer"]])).await;
    assert_eq!(shown(boss), text, "the server's owner, in the drive");
    assert!(w.named(&shown("eve")).is_none(), "eve, taken out of the drive, reads: {}", shown("eve"));
}

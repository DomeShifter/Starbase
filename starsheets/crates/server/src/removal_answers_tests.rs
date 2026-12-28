//! Card 694: what the server really answers when a removal fails or stops at any step, and what is
//! true afterwards, in `removal_answers.json`. The page's tests hold its sentences against that file.

use serde_json::{Value, json};

use crate::failed_read_moves_tests::{W, enc, ok, world};
use crate::tests::{Got, cookie_of, post, send};
use crate::{auth, removal, spaces};

const FILE: &str = include_str!("../../../app/src/account/removal_answers.json");

/// ann has a notebook, a shared drive for herself, a file with a public link and one in the Bin.
async fn anns_world() -> (W, String) {
    let w = world().await;
    crate::lockstat::as_request(|| {
        let mut users = auth::load(&w.app.store);
        users.iter_mut().find(|u| u["username"] == "ann").unwrap().insert("name".into(), json!("Ann"));
        auth::save(&w.app.store, &users).unwrap();
    });
    let ann = cookie_of(&post(&w.app, &w.ip, "/api/login", "", json!({"username": "ann", "password": "longpassword"})).await);
    ok(&post(&w.app, &w.ip, "/api/notes", &ann, json!({"name": "Diary"})).await, "a notebook");
    ok(&post(&w.app, &w.ip, "/api/drives", &ann, json!({"name": "Team"})).await, "a drive");
    let r = send(&w.app, &w.ip, "POST", "/api/files?name=old.jpg&as_is=1&folder=ann", &ann, &[], b"x".to_vec()).await;
    ok(&r, "upload");
    ok(&w.call("DELETE", &format!("/api/files/{}", r.json["id"].as_str().unwrap()), &ann).await, "to the Bin");
    let link = post(&w.app, &w.ip, &format!("/api/files/{}/sharing", w.file), &ann, json!({"public": {"on": true, "expires": ""}})).await;
    ok(&link, "a public link");
    let token = link.json["public"]["token"].as_str().unwrap().to_string();
    (w, token)
}

fn told(g: &Got) -> Value {
    json!([g.status, g.json])
}

async fn people(w: &W) -> Value {
    let mut g = w.call("GET", "/api/users", &w.boss).await;
    for u in g.json.as_array_mut().into_iter().flatten() {
        *u = json!({"username": u["username"], "name": u["name"], "id": u["id"]});
    }
    told(&g)
}

/// bea is an owner too, and ann's album can't be saved with boss for now: her folder is his by the time bea
/// puts away the rest.
fn second_owner(w: &W) {
    let s = &w.app.store;
    crate::lockstat::as_request(|| {
        s.save_json(&crate::photolink::albums_file(s, "ann"), &json!({"albums": [{"id": "al1", "name": "Trip", "files": []}]})).unwrap();
        let mut users = auth::load(s);
        users.iter_mut().find(|u| u["username"] == "bea").unwrap().insert("owner".into(), json!(true));
        auth::save(s, &users).unwrap();
    });
    std::fs::create_dir_all(in_boss_way(w).join("x")).unwrap();
}

fn in_boss_way(w: &W) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{}.tmp", crate::photolink::albums_file(&w.app.store, "boss").display()))
}

fn waits(g: &Got) -> bool {
    g.json["folders"].as_array().expect("a list").contains(&json!("ann"))
}

/// Asks for the removal with `hurt` done to the server between the question and the removal; `step`:
/// the server stops there. Then reads what the page reads. `None`: it didn't stop.
async fn case(name: &str, end: bool, step: Option<usize>, hurt: &dyn Fn(&W)) -> Option<Value> {
    let (w, token) = anns_world().await;
    let look = "/api/users/removal?username=ann";
    let preview = w.call("GET", look, &w.boss).await;
    ok(&preview, "what it would do");
    let id = preview.json["id"].as_str().unwrap().to_string();
    hurt(&w);
    let answer = if let Some(step) = step {
        let ask = removal::Ask { by: "boss", id: Some(&id), end_links: end };
        let s = &w.app.store;
        if !crate::store::stopped_at(step, || drop(crate::lockstat::as_request(|| spaces::remove(s, "ann", &ask)))) {
            return None;
        }
        crate::lockstat::as_request(|| crate::start::finish_stopped(s));
        crate::lockstat::as_request(|| s.synced_index().and_then(|_| s.synced_folders())).unwrap();
        Value::Null
    } else {
        let links = if end { "end" } else { "keep" };
        told(&w.call("DELETE", &format!("/api/users?username=ann&id={}&links={links}", enc(&id)), &w.boss).await)
    };
    let (people, again, waiting) = (people(&w).await, w.call("GET", look, &w.boss).await, w.call("GET", "/api/users/removal", &w.boss).await);
    let account = crate::lockstat::as_request(|| auth::users(&w.app.store).iter().any(|u| u.id == id));
    let mut v = json!({"name": name, "end": end, "preview": told(&preview), "answer": answer, "people": people, "again": told(&again),
    "waiting": told(&waiting), "truth": {
        "account": account,
        "waits": waits(&waiting),
        "folder": w.app.store.full("boss/Removed – ann/Trip/a.csv").is_file(),
        "opens": w.call("GET", &format!("/api/public/{token}/download"), "").await.status == 200,
    }});
    if waits(&waiting) {
        let (mut by, mut cookie) = ("boss", w.boss.clone());
        if in_boss_way(&w).is_dir() {
            std::fs::remove_dir_all(in_boss_way(&w)).unwrap();
            let body = json!({"username": "bea", "password": "longpassword"});
            (by, cookie) = ("bea", cookie_of(&post(&w.app, &w.ip, "/api/login", "", body).await));
        }
        v["put_by"] = json!(by);
        let put = w.call("POST", "/api/users/removal?folder=ann", &cookie).await;
        let after = w.call("GET", "/api/users/removal", &w.boss).await;
        v["truth"]["waits_after"] = json!(waits(&after));
        v["truth"]["folder_after"] = json!(w.app.store.full("boss/Removed – ann/Trip/a.csv").is_file());
        v["truth"]["opens_after"] = json!(w.call("GET", &format!("/api/public/{token}/download"), "").await.status == 200);
        v["truth"]["stayed"] = json!(w.app.store.full("boss/Removed – ann/.bin").is_dir());
        (v["put"], v["waiting_after"]) = (told(&put), told(&after));
    }
    // The ids are new each time.
    let mut text = v.to_string();
    for u in v["people"][1].as_array().into_iter().flatten().chain([&json!({"username": "ann", "id": id})]) {
        let (id, name) = (u["id"].as_str().unwrap(), u["username"].as_str().unwrap());
        if !id.is_empty() {
            text = text.replace(id, &format!("{name}-id"));
        }
    }
    Some(serde_json::from_str(&text).unwrap())
}

#[tokio::test]
async fn the_page_knows_every_answer_a_removal_can_end_with() {
    let mut all: Vec<Value> = Vec::new();
    for end in [false, true] {
        all.push(case("it works", end, None, &|_| {}).await.unwrap());
        for file in ["users.json", "publiclinks.json", "index.json", "folders.json", "bin.json", "shares.json", "unfinished-removals.json"] {
            all.push(case(&format!("{file} can't be saved"), end, None, &|w| w.block(file)).await.unwrap());
        }
        for step in 1.. {
            assert!(step < 60);
            let Some(v) = case(&format!("it stops at step {step}"), end, Some(step), &|_| {}).await else { break };
            all.push(v);
        }
    }
    let in_the_way = |w: &W| {
        std::fs::create_dir_all(w.app.store.full("boss")).unwrap();
        let _ = std::fs::remove_dir_all(w.app.store.full("boss/.bin"));
        std::fs::write(w.app.store.full("boss/.bin"), "in the way").unwrap();
    };
    all.push(case("nothing can go to the Bin", false, None, &in_the_way).await.unwrap());
    let mounted = |w: &W| std::fs::create_dir(w.app.store.full("ann/starbase-mounts")).unwrap();
    all.push(case("a server folder is connected meanwhile", false, None, &mounted).await.unwrap());
    let owner = |w: &W| {
        crate::lockstat::as_request(|| {
            let mut users = auth::load(&w.app.store);
            users.iter_mut().find(|u| u["username"] == "ann").unwrap().insert("owner".into(), json!(true));
            auth::save(&w.app.store, &users).unwrap();
        });
    };
    all.push(case("ann is an owner meanwhile", false, None, &owner).await.unwrap());
    all.push(case("another owner puts away the rest", true, None, &second_owner).await.unwrap());
    let gone = |w: &W| {
        let ask = removal::Ask { by: "boss", id: None, end_links: false };
        crate::lockstat::as_request(|| spaces::remove(&w.app.store, "ann", &ask)).unwrap();
    };
    all.push(case("another owner was first", false, None, &gone).await.unwrap());

    // A step that ends as an earlier one did adds nothing.
    let mut seen: Vec<Value> = Vec::new();
    all.retain(|v| {
        let mut same = v.clone();
        same["name"] = Value::Null;
        let new = !seen.contains(&same);
        seen.push(same);
        new
    });
    let now = all.iter().map(Value::to_string).collect::<Vec<_>>().join(",\n");
    let now = format!("[\n{now}\n]\n");
    if now != FILE {
        let new = std::env::temp_dir().join("removal_answers.new.json");
        std::fs::write(&new, &now).unwrap();
        panic!("the server answers otherwise now: look through {}, then it goes in app/src/account/removal_answers.json", new.display());
    }
}

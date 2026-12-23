//! Card 336 S6: with sign-in off nobody is asking, whatever name the address carries.
use std::collections::HashMap;

use serde_json::{Value, json};

use crate::store::{Caller, Reply};
use crate::tests::{Got, app, cookie_of, owned, post, send};
use crate::{Shared, auth, gate};

#[tokio::test]
async fn a_made_up_who_is_nobody_with_sign_in_off() {
    let (app, ip) = (app(false), "10.9.9.7");
    // An upload begun with a name in the address is listed for whoever asks, with a name or without.
    let up = post(&app, ip, "/api/files/uploads?name=Big.bin&size=5&as_is=1&who=mallory", "", json!(null)).await;
    assert!(up.status < 300, "{} {:?}", up.status, up.json);
    for uri in ["/api/files/uploads", "/api/files/uploads?who=mallory", "/api/files/uploads?who=eve"] {
        let l = send(&app, ip, "GET", uri, "", &[], vec![]).await;
        assert_eq!((l.status, &l.json["uploads"][0]["upload"]), (200, &up.json["upload"]), "{uri}: {:?}", l.json);
    }
    // A job of many files: the same.
    let id = send(&app, ip, "POST", "/api/files?name=Sums.txt", "", &[], b"one".to_vec()).await.json["id"].clone();
    let g = post(&app, ip, "/api/files/batch?who=mallory", "", json!({"op": "bin", "ids": [id]})).await;
    assert_eq!(g.status, 202, "{:?}", g.json);
    let job = g.json["job"].as_str().unwrap();
    for tail in ["", "?who=mallory", "?who=eve"] {
        let r = send(&app, ip, "GET", &format!("/api/files/batch/{job}{tail}"), "", &[], vec![]).await;
        assert_eq!(r.status, 200, "{tail}: {:?}", r.json);
    }
    assert_eq!(send(&app, ip, "GET", "/api/files/batch/nojob", "", &[], vec![]).await.status, 404, "control: no such job");
}

const ASKED: [(&str, &str); 4] = [("who", "boss"), ("space", "boss"), ("refused", "{\"x\":\"no\"}"), ("can_restore", "1")];

fn words(p: &[&str]) -> Vec<String> {
    p.iter().map(|w| w.to_string()).collect()
}

/// The gate says who asks from the sign-in, and hands on none of the four words the person sent.
#[tokio::test]
async fn the_gate_names_the_caller_from_the_sign_in() {
    let (on, _, _) = owned().await;
    let boss = auth::users(&on.store).into_iter().find(|u| u.username == "boss").unwrap();
    let off = app(false);
    for (app, me, who) in [(&on, Some(boss), "boss"), (&off, None, "")] {
        for p in [&["files"][..], &["files", "batch"], &["files", "uploads"], &["transfers"], &["bin"], &["usage"]] {
            let sent = [("who", "eve"), ("refused", "{}"), ("can_restore", "1"), ("space", "boss"), ("keep", "me")];
            let q = sent.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let Ok((q, by)) = gate(app, "GET", &words(p), q, me.clone(), b"").await else { panic!("{p:?} refused") };
            assert_eq!(by.who, who, "{p:?}");
            assert_eq!(q, [("keep".to_string(), "me".to_string())].into(), "{p:?}");
        }
    }
}

/// The store asked straight, with all four words in the address and a caller that says otherwise.
#[tokio::test]
async fn the_store_reads_the_caller_never_the_address() {
    let (app, ip, boss) = owned().await;
    let sent: HashMap<String, String> = ASKED.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let up = post(&app, &ip, "/api/files/uploads?name=Mine.bin&size=5&as_is=1", &boss, json!(null)).await;
    assert!(up.status < 300, "{:?}", up.json);
    // Under the store lock, as main.rs asks: a job started here writes its record on its own thread.
    let ask = |m: &str, p: &[&str], by: &Caller, body: &[u8]| {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        match app.store.route(m, &words(p), &sent, by, None, body) {
            Ok(Reply::Json(v, code)) => (code, v),
            Ok(_) => panic!("not an answer in words"),
            Err(b) => (b.code, json!(b.msg)),
        }
    };
    let nobody = Caller::default();
    let me = Caller { who: "boss".into(), space: "boss".into(), ..Default::default() };
    // who: an upload is shown to whoever started it.
    let mine = |by: &Caller| ask("GET", &["files", "uploads"], by, b"").1["uploads"].as_array().map(Vec::len);
    assert_eq!((mine(&nobody), mine(&me)), (Some(0), Some(1)));
    // space: nobody's storage and nobody's Bin are refused.
    for p in ["usage", "bin"] {
        assert_eq!((ask("GET", &[p], &nobody, b"").0, ask("GET", &[p], &me, b"").0), (400, 200), "{p}");
    }
    assert!(app.store.bin_page_listing(&nobody).is_none() && app.store.bin_page_listing(&me).is_some());
    // refused: a job of many files nobody checked does not start, whatever the address says.
    for body in [json!({"op": "bin", "ids": ["nofile"]}), json!({"op": "move", "ids": ["nofile"], "folder": "boss"})] {
        let body = body.to_string().into_bytes();
        assert_eq!(ask("POST", &["files", "batch"], &me, &body).0, 500);
        let checked = Caller { refused: Some(Default::default()), ..me.clone() };
        assert_eq!(ask("POST", &["files", "batch"], &checked, &body).0, 202, "control: a checked one does");
    }
    // Putting many back is into the caller's own Bin.
    let back = json!({"op": "restore", "items": ["Gone.txt"]}).to_string().into_bytes();
    assert_eq!((ask("POST", &["files", "batch"], &nobody, &back).0, ask("POST", &["files", "batch"], &me, &back).0), (400, 202));
}

/// The job's answer once it has ended.
async fn ended(app: &Shared, ip: &str, who: &str, started: &Got) -> Value {
    assert_eq!(started.status, 202, "{:?}", started.json);
    let uri = format!("/api/files/batch/{}", started.json["job"].as_str().unwrap());
    for _ in 0..500 {
        let r = send(app, ip, "GET", &uri, who, &[], vec![]).await;
        assert_eq!(r.status, 200, "{:?}", r.json);
        if r.json["state"] != "running" {
            return r.json;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the job never ended")
}

/// Undo of a many-file delete, as a member: what the job binned goes back from her own Bin.
#[tokio::test]
async fn a_member_puts_many_files_back() {
    let (app, ip, boss) = owned().await;
    let (mia, pw) = ("s336kmia", "s336kpassword");
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": mia, "name": "Mia", "password": pw})).await.status, 200);
    let mia = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": mia, "password": pw})).await);
    let mut ids = Vec::new();
    for name in ["One.txt", "Two.txt"] {
        let made = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &mia, &[], name.as_bytes().to_vec()).await;
        ids.push(made.json["id"].as_str().unwrap().to_string());
    }
    let binned = ended(&app, &ip, &mia, &post(&app, &ip, "/api/files/batch", &mia, json!({"op": "bin", "ids": ids})).await).await;
    assert_eq!((&binned["binned"], binned["results"].as_array().map(Vec::len)), (&json!(2), Some(2)), "{binned}");
    let undo = json!({"op": "restore", "items": binned["results"]});
    // The owner sending the same names looks in his own Bin, whatever the address says.
    let not_his = ended(&app, &ip, &boss, &post(&app, &ip, "/api/files/batch?space=s336kmia&who=s336kmia", &boss, undo.clone()).await).await;
    assert_eq!((&not_his["restored"], not_his["failed"].as_array().map(Vec::len)), (&json!(0), Some(2)), "{not_his}");
    assert_ne!(send(&app, &ip, "GET", &format!("/api/files/{}", ids[0]), &mia, &[], vec![]).await.status, 200, "still in the Bin");
    let back = ended(&app, &ip, &mia, &post(&app, &ip, "/api/files/batch", &mia, undo).await).await;
    assert_eq!((&back["restored"], back["failed"].as_array().map(Vec::len)), (&json!(2), Some(0)), "{back}");
    let list = send(&app, &ip, "GET", "/api/files", &mia, &[], vec![]).await.json.to_string();
    assert!(list.contains("One.txt") && list.contains("Two.txt"), "{list}");
}

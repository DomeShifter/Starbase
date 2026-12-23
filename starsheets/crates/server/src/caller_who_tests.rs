//! Card 336 S6: with sign-in off nobody is asking, whatever name the address carries.
use std::collections::HashMap;

use serde_json::json;

use crate::store::{Caller, Reply};
use crate::tests::{app, owned, post, send};
use crate::{auth, gate};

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
    let ask = |m: &str, p: &[&str], by: &Caller, body: &[u8]| match app.store.route(m, &words(p), &sent, by, None, body) {
        Ok(Reply::Json(v, code)) => (code, v),
        Ok(_) => panic!("not an answer in words"),
        Err(b) => (b.code, json!(b.msg)),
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

//! Card 356 S2: POST /api/files/{file}/add-sheets and PUT /api/files/{file}/thumb check the
//! person's ROLE before the file's TYPE. Someone with no access gets the same 404 as for a made-up
//! file; a viewer gets 403 (not the 400 that would tell them the file's type); someone who may
//! edit keeps today's answers, including the 400 for the wrong kind of file.

use serde_json::json;

use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

struct Setup {
    app: Shared,
    ip: String,
    ann: String,
    vic: String,
    eve: String,
    bob: String,
    id: String,
    fake: String,
}

async fn setup() -> Setup {
    let (app, ip, boss) = owned().await;
    let mut ck = Vec::new();
    for u in ["rfann", "rfvic", "rfeve", "rfbob"] {
        let pw = format!("{u}{u}password");
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await;
        assert_eq!(r.status, 200, "add {u}: {}", r.json);
        ck.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": pw})).await));
    }
    let up = send(&app, &ip, "POST", "/api/files?name=rf.csv&as_is=1&folder=rfann", &ck[0], &[], b"a,1\n".to_vec()).await;
    assert_eq!(up.status, 201, "upload: {}", up.json);
    let id = up.json["id"].as_str().unwrap().to_string();
    let sh = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ck[0], json!({"people": {"rfvic": "view", "rfeve": "edit"}})).await;
    assert_eq!(sh.status, 200, "share: {}", sh.json);
    let mut fake = crate::store::random_hex(id.len().div_ceil(2) + 1);
    fake.truncate(id.len());
    assert_ne!(fake, id);
    let [ann, vic, eve, bob]: [String; 4] = ck.try_into().unwrap();
    Setup { app, ip, ann, vic, eve, bob, id, fake }
}

fn text(g: &Got) -> String {
    String::from_utf8_lossy(&g.bytes).to_string()
}

async fn check(s: &Setup, method: &str, tail: &str, body: &[u8]) {
    let go = |who: &str, id: &str| {
        let uri = format!("/api/files/{id}/{tail}");
        let who = who.to_string();
        let body = body.to_vec();
        async move { send(&s.app, &s.ip, method, &uri, &who, &[], body).await }
    };
    let real = go(&s.bob, &s.id).await;
    let made_up = go(&s.bob, &s.fake).await;
    assert_eq!(real.status, 404, "{method} {tail}: no access answers 404: {}", text(&real));
    assert_eq!(
        (real.status, text(&real).replace(&s.id, "ID")),
        (made_up.status, text(&made_up).replace(&s.fake, "ID")),
        "{method} {tail}: no access answers like a made-up file"
    );
    let vic = go(&s.vic, &s.id).await;
    assert_eq!(vic.status, 403, "{method} {tail}: a viewer is refused by role, not told the type: {}", text(&vic));
    let eve = go(&s.eve, &s.id).await;
    assert_eq!(eve.status, 400, "{method} {tail}: an editor still gets the wrong-type answer: {}", text(&eve));
    let ann = go(&s.ann, &s.id).await;
    assert_eq!(ann.status, 400, "{method} {tail}: the owner still gets the wrong-type answer: {}", text(&ann));
}

#[tokio::test]
async fn role_first_add_sheets() {
    let s = setup().await;
    check(&s, "POST", "add-sheets?name=more.xlsx", b"not a sheet").await;
}

#[tokio::test]
async fn role_first_thumb() {
    let s = setup().await;
    check(&s, "PUT", "thumb?version=v1", b"png").await;
}

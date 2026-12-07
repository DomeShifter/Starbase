//! Card 296: `GET /api/storage/watch` (how each storage folder hears about outside changes) is
//! for the server's owner only. A normal user, someone with a "Can edit" share, a public-link
//! visitor and a request with no login are all refused, and the refusal says nothing about roots.

use serde_json::json;

use super::*;
use crate::tests::{cookie_of, owned, post, send};

fn refused(r: &crate::tests::Got, what: &str, status: u16) {
    assert_eq!(r.status, status, "{what}: {}", r.json);
    let text = r.json.to_string();
    assert!(r.json.get("roots").is_none(), "{what}: {text}");
    for word in ["root", "method", "path", "My files", "/"] {
        assert!(!text.contains(word), "{what} leaks {word:?}: {text}");
    }
}

#[tokio::test]
async fn only_the_server_owner_sees_how_storage_is_watched() {
    let (app, ip, boss) = owned().await;
    for (u, n) in [("ann", "Ann"), ("eve", "Eve")] {
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": n, "password": format!("{u}password")})).await.status, 200);
    }
    let login = |u: &str| {
        let body = json!({"username": u, "password": format!("{u}password")});
        let (app, ip) = (app.clone(), ip.clone());
        async move { cookie_of(&post(&app, &ip, "/api/login", "", body).await) }
    };
    let (ann, eve) = (login("ann").await, login("eve").await);

    // Ann owns a file and gives Eve "Can edit" and the world a public link.
    let up = send(&app, &ip, "POST", "/api/files?name=Plan.csv&as_is=1&folder=ann", &ann, &[], b"a\n".to_vec()).await;
    let id = up.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", up.json)).to_string();
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"eve": "edit"}, "public": {"on": true}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let token = g.json["public"]["token"].as_str().expect("a public token").to_string();

    let get = |cookie: String, uri: String| {
        let (app, ip) = (app.clone(), ip.clone());
        async move { send(&app, &ip, "GET", &uri, &cookie, &[], vec![]).await }
    };
    let watch = "/api/storage/watch".to_string();

    // The owner: 200 with the roots list.
    let r = get(boss.clone(), watch.clone()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(r.json["roots"].is_array(), "owner gets each root's method: {}", r.json);

    refused(&get(ann.clone(), watch.clone()).await, "normal user", 403);
    refused(&get(eve.clone(), watch.clone()).await, "Can edit share", 403);

    // A public-link visitor has no account: they open the link, then try the endpoint.
    let page = get(String::new(), format!("/api/public/{token}")).await;
    assert!(page.status < 400, "the public link opens: {}", page.status);
    refused(&get(String::new(), watch.clone()).await, "public-link visitor", 401);
    refused(&get(String::new(), format!("{watch}?link={token}")).await, "public-link visitor with the token", 401);
    refused(&get(String::new(), format!("{watch}?token={token}")).await, "public-link visitor with the token", 401);

    // No login at all.
    refused(&get("garbage".into(), watch).await, "no login", 401);
}

//! A page knows whose it is by the account's id, which stays that account's alone (card 647).
#![allow(clippy::unwrap_used, reason = "tests")]
use starbase_design::page_person::{ACCOUNT, PAGE_ACCOUNT, PERSON, STATUS};

use super::tests::{SAME, cookie_of, owned, post, send};
use super::*;

/// Made, signed in, asked and removed, twice: the same username, two accounts.
#[tokio::test]
async fn page_account_a_reply_names_the_account_and_a_write_is_for_its_own() {
    let (app, ip, boss) = owned().await;
    let mut seen: Vec<String> = vec![];
    for _ in 0..2 {
        let made = post(&app, &ip, "/api/users", &boss, json!({"username": "s647ann", "name": "Ann", "password": "s647password"})).await;
        assert_eq!(made.status, 200, "{:?}", made.json);
        let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "s647ann", "password": "s647password"})).await);
        for uri in ["/api/info", "/api/files", "/api/files/0000000000000000"] {
            let got = send(&app, &ip, "GET", uri, &ann, &[], vec![]).await;
            assert_eq!(got.headers[PERSON], "s647ann", "{uri}");
            assert_eq!(got.headers[ACCOUNT], auth::account_id(&app.store, "s647ann").as_str(), "{uri}");
        }
        let id = auth::account_id(&app.store, "s647ann");
        let write =
            async |page: &str| send(&app, &ip, "POST", "/api/files?name=t.txt&as_is=1", &ann, &[SAME, (PAGE_ACCOUNT, page)], b"x".to_vec()).await;
        for old in &seen {
            let got = write(old).await;
            assert_eq!((got.status, &got.json["other_person"]), (STATUS, &json!(true)));
        }
        assert_eq!(write(&id).await.status, 201);
        seen.push(id);
        assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=s647ann", &boss, &[], vec![]).await.status, 200);
    }
    assert_ne!(seen[0], seen[1]);
}

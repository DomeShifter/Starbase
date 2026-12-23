//! Card 514, third round: a username that was removed once and is in use again. One failed read of
//! the account list, whichever it is, never touches the living person who has the name.

use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::failed_read_moves_tests::{Picture, W, has_account, ok, person, removed, world};
use crate::tests::post;

/// The disk and the records, and what else a removal ends: sign-ins, retired names, stars.
fn all_of(w: &W) -> (Picture, BTreeMap<String, Vec<u8>>) {
    let meta = w.app.store.meta();
    let mut more = BTreeMap::new();
    let mut add = |p: &Path| {
        more.insert(p.strip_prefix(&meta).unwrap().to_string_lossy().into_owned(), std::fs::read(p).unwrap_or_default());
    };
    for name in ["sessions.json", "retired.json"] {
        add(&meta.join(name));
    }
    for e in std::fs::read_dir(meta.join("people")).into_iter().flatten().flatten() {
        add(&e.path());
    }
    (w.picture(), more)
}

/// `name` was an account, was removed, and is one again. Returns the id of their file.
async fn again(w: &W, name: &str) -> String {
    let old = person(w, name).await;
    ok(&w.call("DELETE", &format!("/api/users?username={name}"), &w.boss).await, "the first one is removed");
    removed(w, name, &old);
    person(w, name).await
}

#[tokio::test]
async fn making_an_account_never_touches_the_person_who_has_the_name() {
    let w = world().await;
    again(&w, "cat").await;
    let new = json!({"username": "cat", "name": "Other", "password": "longpassword"});
    for n in 0.. {
        assert!(n < 60, "more than 60 reads");
        let before = all_of(&w);
        w.arm("users.json", n);
        let got = post(&w.app, &w.ip, "/api/users", &w.boss, new.clone()).await;
        let fired = w.fired("users.json");
        assert!(got.status >= 300, "read {n}: a second cat: {}", got.json);
        assert!(all_of(&w) == before, "read {n} of the accounts failed, refused ({}), but something changed", got.json);
        if !fired {
            assert!(n > 1 && got.json.to_string().contains("taken"), "{}", got.json);
            break;
        }
    }
}

#[tokio::test]
async fn single_sign_on_never_touches_the_person_who_has_the_name() {
    let w = world().await;
    again(&w, "cat").await;
    let mut cfg = crate::oidc_tests::config("https://id.example.com");
    cfg.auto_create = Some(true);
    for n in 0.. {
        assert!(n < 60, "more than 60 reads");
        let who = oidc::Identity {
            issuer: "https://id.example.com".into(),
            subject: format!("sub{n}"),
            username: "cat".into(),
            name: "Other".into(),
            email: String::new(),
            groups: Vec::new(),
        };
        let mut before = all_of(&w);
        w.arm("users.json", n);
        let got = crate::lockstat::as_request(|| oidc::account(&w.app.store, &cfg, &who, None));
        let fired = w.fired("users.json");
        let mut after = all_of(&w);
        if let Ok(u) = &got {
            // A new account under a free name, and nothing else.
            assert!(!before.0.0.contains_key(&u.username) && u.username != "cat", "{}", u.username);
            assert!(after.0.0.remove(&u.username).is_some(), "their own folder");
            let accounts = |p: &mut Picture| p.1.remove(5)["users"].as_array().unwrap().clone();
            let (was, mut now) = (accounts(&mut before.0), accounts(&mut after.0));
            now.retain(|a| a["username"] != u.username.as_str());
            assert!(now == was, "read {n}: the others' accounts stay");
        }
        assert!(after == before, "read {n} of the accounts failed ({:?}), but something changed", got.map(|u| u.username));
        if !fired {
            assert!(n > 1 && has_account(&w, "cat2"));
            break;
        }
    }
}

#[tokio::test]
async fn removing_a_name_used_before_is_done_whole_or_not_at_all() {
    let w = world().await;
    for n in 0.. {
        assert!(n < 60, "more than 60 reads");
        let who = format!("c{n}");
        let file = again(&w, &who).await;
        let before = all_of(&w);
        w.arm("users.json", n);
        let got = w.call("DELETE", &format!("/api/users?username={who}"), &w.boss).await;
        let fired = w.fired("users.json");
        if got.status < 300 {
            removed(&w, &who, &file);
        } else {
            assert!(all_of(&w) == before, "read {n} of the accounts failed, refused ({}), but something changed", got.json);
        }
        if !fired {
            assert!(n > 1);
            return ok(&got, "removed");
        }
    }
}

#[tokio::test]
async fn an_owner_whose_name_was_used_before_is_never_removed() {
    let w = world().await;
    again(&w, "cat").await;
    crate::lockstat::as_request(|| auth::set_owner_by_group(&w.app.store, "cat", true)).unwrap();
    for n in 0.. {
        assert!(n < 60, "more than 60 reads");
        let before = all_of(&w);
        w.arm("users.json", n);
        let got = w.call("DELETE", "/api/users?username=cat", &w.boss).await;
        let fired = w.fired("users.json");
        assert!(got.status >= 300, "read {n}: an owner was removed: {}", got.json);
        assert!(all_of(&w) == before, "read {n} of the accounts failed, refused ({}), but something changed", got.json);
        if !fired {
            assert!(n > 1);
            break;
        }
    }
}

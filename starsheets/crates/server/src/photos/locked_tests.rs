//! The Locked folder through the router: hidden everywhere, password to open, move in and out.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn count(g: &Got, key: &str) -> usize {
    g.json[key].as_array().map_or(0, Vec::len)
}

#[tokio::test]
async fn locked_pictures_are_hidden_until_the_owner_types_the_password() {
    let root = tmp("locked");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("lkann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for p in ["lkann/Trip/a.jpg", "lkann/Trip/b.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(60, 40))).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let (a, b) = (&ids["lkann/Trip/a.jpg"], &ids["lkann/Trip/b.jpg"]);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=lkann/Trip", Some("lkann"), &[], "").await.status, 200);
    let folder_id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "lkann/Trip").unwrap().0;
    sharing::set(
        &app.store,
        sharing::Item::Folder(&folder_id),
        &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    let t = Instant::now();
    while count(&get(&app, "/api/photos?folder=lkann/Trip", Some("lkann"), &[]).await, "photos") < 2 {
        assert!(t.elapsed() < Duration::from_secs(60), "never listed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(get(&app, "/api/photos/locked", None, &[]).await.status, 401);

    // Move a.jpg in: everyone loses it everywhere; a stranger's id and a repeat change nothing.
    assert_eq!(post(&app, "/api/photos/locked/add", "bob", json!({"files": [a]})).await.json["changed"], 0, "not Bob's");
    assert_eq!(post(&app, "/api/photos/locked/add", "lkann", json!({"files": [a, a, "nosuchid"]})).await.json["changed"], 1);
    for who in ["lkann", "bob", "boss"] {
        let g = get(&app, "/api/photos?folder=lkann/Trip", Some(who), &[]).await;
        assert!(!g.json.to_string().contains(a.as_str()), "{who}: {}", g.json);
    }
    assert_eq!(count(&get(&app, "/api/photos?folder=lkann/Trip", Some("lkann"), &[]).await, "photos"), 1);
    assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256"), Some("lkann"), &[]).await.status, 403, "no thumbnail while locked");
    let boss = auth::check(&app.store, "boss", "bosspassword").unwrap();
    assert_eq!(sharing::file_role(&app.store, true, Some(&boss), a), sharing::Role::None, "not even the server's owner");
    let drive = get(&app, "/api/files", Some("lkann"), &[]).await;
    assert!(!drive.json.to_string().contains(a.as_str()), "Drive list: {}", drive.json);
    for u in ["/api/photos/albums", "/api/photos/places", "/api/photos/events"] {
        assert!(!get(&app, u, Some("lkann"), &[]).await.json.to_string().contains(a.as_str()), "{u}");
    }
    assert!(crate::photos::locked::may_be_locked(&app.store, a, "lkann/Trip/a.jpg"), "a public link looks here too");

    // Closed: no list, no move out. Wrong password refused; right one opens.
    assert_eq!(get(&app, "/api/photos/locked", Some("lkann"), &[]).await.json["unlocked"], false);
    assert_eq!(post(&app, "/api/photos/locked/remove", "lkann", json!({"files": [a]})).await.status, 403);
    assert_eq!(post(&app, "/api/photos/locked/unlock", "lkann", json!({"password": "nope"})).await.status, 401);
    assert_eq!(post(&app, "/api/photos/locked/unlock", "bob", json!({"password": "lkannpassword"})).await.status, 401);
    assert_eq!(post(&app, "/api/photos/locked/unlock", "lkann", json!({"password": "lkannpassword"})).await.status, 200);
    let g = get(&app, "/api/photos/locked", Some("lkann"), &[]).await;
    assert_eq!((g.json["unlocked"].as_bool(), count(&g, "photos")), (Some(true), 1), "{}", g.json);
    assert_ne!(get(&app, &format!("/api/photos/thumb/{a}/256"), Some("lkann"), &[]).await.status, 403);
    // Even open, it isn't in the normal library; Bob still sees nothing and can't open Locked.
    assert_eq!(count(&get(&app, "/api/photos?folder=lkann/Trip", Some("lkann"), &[]).await, "photos"), 1);
    assert_eq!(count(&get(&app, "/api/photos?folder=lkann/Trip", Some("bob"), &[]).await, "photos"), 1);
    assert_eq!(get(&app, "/api/photos/locked", Some("bob"), &[]).await.json["unlocked"], false);

    // Relock, then open again and move out.
    assert_eq!(post(&app, "/api/photos/locked/lock", "lkann", json!({})).await.json["unlocked"], false);
    assert_eq!(get(&app, "/api/photos/locked", Some("lkann"), &[]).await.json["unlocked"], false);
    assert_eq!(post(&app, "/api/photos/locked/unlock", "lkann", json!({"password": "lkannpassword"})).await.status, 200);
    assert_eq!(post(&app, "/api/photos/locked/remove", "lkann", json!({"files": [a, b]})).await.json["changed"], 1);
    assert_eq!(count(&get(&app, "/api/photos?folder=lkann/Trip", Some("bob"), &[]).await, "photos"), 2);
}

/// Two servers in one process, each with an account of the same name: one that closes Locked, or
/// removes that account, leaves the other's open. (Kept by name alone, a test that removed its own
/// "ann" closed Locked for the "ann" of `months_tests` between her unlock and her next request.)
#[tokio::test]
async fn locked_open_on_one_server_is_not_closed_by_another() {
    let server = |what: &str| -> Shared {
        let s = Store { root: tmp(what), keep: 3, spaces: true };
        auth::add(&s, "lktwo", "Two", "longpassword").unwrap();
        Arc::new(crate::App::for_test(s).build())
    };
    let (one, other) = (server("lktwo-one"), server("lktwo-other"));
    let unlock = async |app: &Shared| post(app, "/api/photos/locked/unlock", "lktwo", json!({"password": "longpassword"})).await.status;
    let ids = async |app: &Shared| get(app, "/api/photos/locked/ids", Some("lktwo"), &[]).await.status;
    assert_eq!(unlock(&one).await, 200);
    assert_eq!(ids(&other).await, 403, "opened on one server, the other still asks for the password");
    assert_eq!(unlock(&other).await, 200);
    locked::release(&one.store, "lktwo").unwrap();
    assert_eq!((ids(&one).await, ids(&other).await), (403, 200), "the account removed on one server");
    assert_eq!(unlock(&one).await, 200);
    assert_eq!(post(&one, "/api/photos/locked/lock", "lktwo", json!({})).await.status, 200);
    assert_eq!((ids(&one).await, ids(&other).await), (403, 200), "the Lock button on one server");
}

/// The limit on tries holds for each address; one test's tries are not another's.
#[tokio::test]
async fn tries_from_one_address_leave_those_of_another() {
    use crate::guard::{LIMITS, LOGIN_IP, ip_key};
    let s = Store { root: tmp("lktries"), keep: 3, spaces: true };
    auth::add(&s, "lktries", "lktries", "longpassword").unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(unlock_once(&app).await, 200, "control");
    let mine = ip_key("login", Some(super::http::address()));
    LIMITS.freeze_key_part(&mine);
    while LIMITS.take(&mine, LOGIN_IP) {}
    assert_eq!(unlock_once(&app).await, 429, "this address has none left");
    let another = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(unlock_once(&app))
    });
    assert_eq!(another.join().unwrap(), 200, "another one has");
}

async fn unlock_once(app: &Shared) -> u16 {
    post(app, "/api/photos/locked/unlock", "lktries", json!({"password": "longpassword"})).await.status
}

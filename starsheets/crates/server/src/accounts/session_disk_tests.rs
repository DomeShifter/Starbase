//! Card 547: signing in and out when the server's disk is full, or a list can't be saved.

use std::path::PathBuf;

use super::*;
use crate::store::Store;
use crate::store::reserve_tests::{fill_up, room_again};
use crate::tests::{owned, post, send};
use crate::{devices, ended};

fn kept(store: &Store) -> Vec<u8> {
    std::fs::read(store.meta().join("room-to-delete")).unwrap()
}

/// The hashes in the file itself.
fn on_disk(store: &Store) -> Vec<String> {
    store.load_json(&store.meta().join("sessions.json")).keys().cloned().collect()
}

/// The list `name` can be read but not saved, until the folder is removed.
fn unsaveable(store: &Store, name: &str) -> PathBuf {
    let folder = store.meta().join(format!("{name}.tmp"));
    std::fs::create_dir_all(folder.join("x")).unwrap();
    folder
}

fn person(store: &Store, token: &str) -> Option<String> {
    auth::session_user(store, token).map(|u| u.username)
}

#[tokio::test]
async fn signing_in_works_on_a_full_disk() {
    let (app, _, _) = owned().await;
    let boss = auth::users(&app.store).remove(0);
    let checked = auth::password_now(&app.store, "boss").unwrap();
    fill_up(&app.store, libc::ENOSPC, true);
    assert!(auth::new_session(&app.store, "boss").is_err(), "control: an ordinary save is refused");
    let before = kept(&app.store);
    let answer = finish(&app, &boss, checked, "", false);
    room_again();
    assert!(answer.is_ok_and(|r| r.status() == 200));
    assert!(kept(&app.store) != before, "the kept room was used and is there again");
}

#[tokio::test]
async fn only_a_right_code_uses_the_kept_room() {
    let (app, _, _) = owned().await;
    let (store, boss) = (&app.store, auth::users(&app.store).remove(0));
    let setup = twostep::start(store, "boss", "Starbase").unwrap_or_else(|_| panic!("start"));
    let secret = twostep::unbase32(&setup.secret);
    let step = store::now() as u64 / 30;
    let backup = twostep::turn_on(store, "boss", &format!("{:06}", twostep::code_at(&secret, step))).unwrap_or_else(|_| panic!("turn on"));
    let checked = auth::password_now(store, "boss").unwrap();
    fill_up(store, libc::ENOSPC, true);
    let before = kept(store);
    let changed = finish(&app, &boss, Some("another".into()), &backup[0], false);
    let none = finish(&app, &boss, checked.clone(), "", false);
    let wrong = finish(&app, &boss, checked.clone(), "nonsense", false);
    let same = kept(store) == before;
    let right = finish(&app, &boss, checked, &backup[0], false);
    room_again();
    assert!(matches!(changed, Err(NotIn::Changed)) && matches!(none, Err(NotIn::NeedsCode)) && matches!(wrong, Err(NotIn::WrongCode)));
    assert!(same, "none of them used it");
    assert!(right.is_ok_and(|r| r.status() == 200) && kept(store) != before);
}

#[tokio::test]
async fn a_full_disk_uses_the_kept_room() {
    let (app, _, boss) = owned().await;
    let store = &app.store;
    let token = boss.split_once('=').unwrap().1;
    fill_up(store, libc::EDQUOT, true);
    let before = kept(store);
    // Nobody's: nothing to save.
    let nobody = auth::end_session(store, "nonsense").is_ok() && kept(store) == before;
    let out = auth::end_session(store, token);
    room_again();
    assert!(nobody && out.is_ok());
    assert!(on_disk(store).is_empty() && kept(store) != before);
}

#[tokio::test]
async fn a_full_disk_with_no_room_kept() {
    let (app, ip, boss) = owned().await;
    let signed_in = async || send(&app, &ip, "GET", "/api/info", &boss, &[], vec![]).await.json["signed_in"].clone();
    assert_eq!(signed_in().await, true);
    let folder = unsaveable(&app.store, "sessions.json");
    let bye = post(&app, &ip, "/api/logout", &boss, json!({})).await;
    assert_eq!((bye.status, &bye.json["ok"], &bye.json["note"]), (200, &json!(true), &json!(OUT_NOT_SAVED)));
    assert_eq!(on_disk(&app.store).len(), 1, "control: it wasn't saved");
    assert_eq!(signed_in().await, false);
    assert!(auth::sessions_now(&app.store).unwrap().is_empty());
    assert!(auth::session_over(&app.store, boss.split_once('=').unwrap().1).unwrap());
    std::fs::remove_dir_all(folder).unwrap();
    // The next save of the list leaves it out, and then nothing is remembered.
    let next = auth::new_session(&app.store, "boss").unwrap();
    assert_eq!(on_disk(&app.store), [auth::token_hash(&next)]);
    let mut list = serde_json::Map::from_iter([(auth::token_hash(boss.split_once('=').unwrap().1), json!({}))]);
    ended::without(&app.store.meta().join("sessions.json"), &mut list);
    assert_eq!(list.len(), 1);
    let bye = post(&app, &ip, "/api/logout", &format!("{}={next}", crate::COOKIE), json!({})).await;
    assert_eq!((bye.status, &bye.json["note"]), (200, &Value::Null), "nothing to say when it was saved");
}

#[tokio::test]
async fn a_full_disk_with_no_room_kept_for_many() {
    let (app, _, boss) = owned().await;
    let store = &app.store;
    let boss = boss.split_once('=').unwrap().1;
    let device = devices::new_token(store, "boss", "Laptop", false).unwrap();
    let hash = devices::hash(&device);
    let folders = [unsaveable(store, "sessions.json"), unsaveable(store, "devices.json")];
    assert_eq!((person(store, boss).as_deref(), devices::user_of(store, &device).as_deref()), (Some("boss"), Some("boss")), "control");
    assert!(auth::end_all_sessions(store, "boss").is_err());
    assert_eq!((person(store, boss), devices::user_of(store, &device)), (None, None));
    assert!(!devices::is_live(store, &hash) && devices::list(store, "boss", None).is_empty());
    for folder in folders {
        std::fs::remove_dir_all(folder).unwrap();
    }
    assert!(!on_disk(store).is_empty(), "control: it wasn't saved");
    assert!(auth::end_all_sessions(store, "boss").is_ok(), "once more");
    assert!(on_disk(store).is_empty());
    assert_eq!(store.load_json(&store.meta().join("devices.json"))["devices"], json!({}));
}

#[tokio::test]
async fn a_full_disk_with_no_room_kept_for_devices() {
    let (app, ip, boss) = owned().await;
    let device = devices::new_token(&app.store, "boss", "Laptop", false).unwrap();
    let id = devices::list(&app.store, "boss", None)[0]["id"].as_str().unwrap().to_string();
    let folder = unsaveable(&app.store, "devices.json");
    let got = send(&app, &ip, "DELETE", &format!("/api/devices?id={id}"), &boss, &[], vec![]).await;
    std::fs::remove_dir_all(folder).unwrap();
    assert!(got.status == 500 && got.json["error"].as_str().is_some_and(|e| e.contains("couldn't be saved")), "{}", got.json);
    assert_eq!(devices::user_of(&app.store, &device), None);
    let none = send(&app, &ip, "DELETE", "/api/devices?id=none", &boss, &[], vec![]).await;
    assert_eq!(none.status, 404, "{}", none.json);
}

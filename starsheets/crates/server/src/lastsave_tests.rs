//! Card 640: the server says when a file was last saved and by whom, over the real routes.

use std::time::{Duration, SystemTime};

use super::tests::{Got, SAME, cookie_of, owned, post, send};
use super::*;

async fn person(app: &Shared, ip: &str, boss: &str, name: &str, shown: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": shown, "password": "s640password"})).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": "s640password"})).await)
}

fn said(got: &Got) -> Value {
    assert_eq!(got.status, 200, "{:?}", got.json);
    got.headers.get("X-Last-Save").map_or(Value::Null, |v| serde_json::from_str(v.to_str().unwrap()).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_says_when_it_was_last_saved_and_by_whom() {
    let (app, ip, boss) = owned().await;
    let ada = person(&app, &ip, &boss, "s640ada", "Ada Löwe").await;
    let ben = person(&app, &ip, &boss, "s640ben", "Ben").await;
    let made = send(&app, &ip, "POST", "/api/files?name=Plan.docx", &ada, &[SAME], b"one".to_vec()).await;
    assert!(made.status < 300, "{:?}", made.json);
    assert_eq!(made.json["last_save"]["you"], true, "a new file: {:?}", made.json);
    let id = made.json["id"].as_str().unwrap().to_string();
    let uri = format!("/api/files/{id}");
    let share = json!({"people": {"s640ben": "edit"}});
    let shared = post(&app, &ip, &format!("{uri}/sharing"), &ada, share).await;
    assert_eq!(shared.status, 200, "{:?}", shared.json);

    // Ben saves: he is told it was him, Ada that it was Ben, at the file's own time.
    let version = made.json["version"].as_str().unwrap().to_string();
    let put = send(&app, &ip, "PUT", &uri, &ben, &[SAME, ("If-Match", &version)], b"two".to_vec()).await;
    assert_eq!(put.status, 200, "{:?}", put.json);
    let path = {
        let _g = app.lock.lock().unwrap();
        app.store.full(&app.store.path_of(&id).unwrap().unwrap())
    };
    let at = lastsave::written(&path).unwrap();
    assert_eq!(put.json["last_save"], json!({"at": at, "by": "Ben", "you": true}));
    assert_eq!(said(&send(&app, &ip, "GET", &uri, &ada, &[], vec![]).await), json!({"at": at, "by": "Ben", "you": false}));
    assert_eq!(said(&send(&app, &ip, "GET", &uri, &ben, &[], vec![]).await)["you"], true);

    // Somebody it isn't shared with hears nothing about it.
    let eve = person(&app, &ip, &boss, "s640eve", "Eve").await;
    let refused = send(&app, &ip, "GET", &uri, &eve, &[], vec![]).await;
    assert!(refused.status >= 400 && refused.headers.get("X-Last-Save").is_none(), "{}", refused.status);
    assert!(!refused.json.to_string().contains("Ben"));

    // A name that is not plain ASCII still goes in a header.
    let version = put.json["version"].as_str().unwrap().to_string();
    let put = send(&app, &ip, "PUT", &uri, &ada, &[SAME, ("If-Match", &version)], b"three".to_vec()).await;
    assert_eq!(put.status, 200, "{:?}", put.json);
    assert_eq!(said(&send(&app, &ip, "GET", &uri, &ben, &[], vec![]).await)["by"], "Ada Löwe");

    // Written later by something that is not Starbase: its time, and nobody's name.
    let later = SystemTime::now() + Duration::from_secs(60);
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(later).unwrap();
    let got = said(&send(&app, &ip, "GET", &uri, &ada, &[], vec![]).await);
    assert_eq!(got, json!({"at": lastsave::written(&path).unwrap()}));

    // Days ago stays days ago, however often it is opened.
    let old = SystemTime::now() - Duration::from_secs(9 * 86_400);
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
    for _ in 0..2 {
        let got = said(&send(&app, &ip, "GET", &uri, &ada, &[], vec![]).await);
        assert_eq!(got["at"], json!(old.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()));
    }
}

/// Opening a file does not read the whole list of changes again: that list has a line for every file.
#[test]
fn who_changed_a_file_is_read_once_until_something_changes() {
    let dir = std::env::temp_dir().join(format!("s640kept{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = crate::store::Store { root: dir.clone(), keep: 2, spaces: true };
    let list = store.meta().join("changed.json");
    store.save_json(&list, &json!({"f1": {"by": "ada", "at": 5}})).unwrap();
    let who = |file: &str| lastsave::made_by(&store, file, 5).map(|(by, _)| by);
    assert_eq!(who("f1").as_deref(), Some("ada"));
    // The same size and time, other words: only a copy in memory still says "ada".
    let time = std::fs::metadata(&list).unwrap().modified().unwrap();
    let text = std::fs::read_to_string(&list).unwrap();
    std::fs::write(&list, text.replace("ada", "bob")).unwrap();
    std::fs::File::options().write(true).open(&list).unwrap().set_modified(time).unwrap();
    assert_eq!(who("f1").as_deref(), Some("ada"), "read again although nothing changed");
    // A change noted by Starbase is seen on the next call.
    crate::spaces::note_changed(&store, "f2", "eve").unwrap();
    assert_eq!((who("f2").as_deref(), who("f1").as_deref()), (Some("eve"), Some("bob")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Looking a file up may write the index (a file moved outside Starbase is searched for): that waits for whoever
/// holds the store lock, or it would put an older index over theirs.
#[tokio::test(flavor = "multi_thread")]
async fn the_look_up_after_a_save_waits_for_the_store_lock() {
    let (app, ip, boss) = owned().await;
    let made = send(&app, &ip, "POST", "/api/files?name=Moved.docx", &boss, &[SAME], b"one".to_vec()).await;
    assert!(made.status < 300, "{:?}", made.json);
    let id = made.json["id"].as_str().unwrap().to_string();
    let index = || std::fs::read(app.store.index_path()).unwrap_or_default();
    let (said, answer) = std::sync::mpsc::channel();
    let before = {
        let _g = app.lock.lock().unwrap();
        let from = app.store.full(&app.store.path_of(&id).unwrap().unwrap());
        std::fs::rename(&from, from.with_file_name("Elsewhere.docx")).unwrap();
        let (before, app2) = (index(), app.clone());
        std::thread::spawn(move || said.send(lastsave::after_save(&app2, None, &id)));
        assert!(answer.recv_timeout(Duration::from_millis(700)).is_err(), "looked up while somebody else held the lock");
        assert_eq!(index(), before, "the index was written while somebody else held the lock");
        before
    };
    let _ = answer.recv_timeout(Duration::from_secs(20)).expect("it goes on once the lock is free");
    assert_ne!(index(), before, "this look-up writes the index, or the test proves nothing");
}

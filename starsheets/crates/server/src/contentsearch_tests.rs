//! Card 693 PR 1: search inside files runs beside everybody's saves, and a hit is given only to somebody
//! who may open the file at the moment of the answer.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use serde_json::{Value, json};

use crate::contentsearch::{hooks, tests::docx};
use crate::sharing::{self, Role};
use crate::tests::{Got, cookie_of, owned, post, send};
use crate::{Shared, auth, mounts};

const ASK: &str = "/api/content-search?q=kangaroo";

/// ann's document with the word in it, shown to bob; cy has nothing.
struct World {
    app: Shared,
    ip: String,
    who: HashMap<&'static str, String>,
    id: String,
}

impl World {
    async fn new() -> World {
        let (app, ip, boss) = owned().await;
        let mut who = HashMap::from([("boss", boss.clone()), ("", String::new())]);
        for u in ["ann", "bob", "cy"] {
            let password = format!("{u}password1");
            assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": password})).await.status, 200);
            who.insert(u, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": password})).await));
        }
        docx(&app.store.full("ann/Plan.docx"), &["A kangaroo in the plan"]);
        let mut w = World { app, ip, who, id: String::new() };
        w.id = w.ids()["ann/Plan.docx"].clone();
        w.show_to(&[("bob", Role::View)]);
        w
    }

    fn ids(&self) -> HashMap<String, String> {
        self.app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect()
    }

    fn show_to(&self, people: &[(&str, Role)]) {
        let people = people.iter().map(|(p, r)| (p.to_string(), *r)).collect();
        let share = sharing::Share { people, link: Role::None, ..Default::default() };
        sharing::set(&self.app.store, sharing::Item::File(&self.id), &share).unwrap();
    }

    async fn go(&self, who: &str, method: &str, uri: &str, body: Vec<u8>) -> Got {
        send(&self.app, &self.ip, method, uri, &self.who[who], &[("if-match", "*")], body).await
    }

    fn start(&self, who: &str, uri: &str) -> tokio::task::JoinHandle<Got> {
        let (app, ip, cookie, uri) = (self.app.clone(), self.ip.clone(), self.who[who].clone(), uri.to_string());
        tokio::spawn(async move { send(&app, &ip, "GET", &uri, &cookie, &[], vec![]).await })
    }

    /// `who` searches; `change` happens after the files were looked at and before the answer.
    async fn answer_after(&self, who: &str, change: impl Future<Output = ()>) -> Got {
        let held = Held::at(&self.app, "answer");
        let search = self.start(who, ASK);
        held.reached(1).await;
        change.await;
        held.go();
        search.await.unwrap()
    }
}

fn hits(g: &Got) -> Vec<String> {
    g.json["hits"].as_array().map(|h| h.iter().map(|h| h["id"].as_str().unwrap().to_string()).collect()).unwrap_or_default()
}

fn nothing(g: &Got, status: u16) {
    let said = String::from_utf8_lossy(&g.bytes);
    assert_eq!((g.status, said.contains("kangaroo"), hits(g).len()), (status, false, 0), "{said}");
}

/// The first search to come to a point stays there until [`Held::go`].
struct Held {
    came: Arc<AtomicUsize>,
    go: mpsc::Sender<()>,
}

impl Held {
    fn at(app: &Shared, point: &'static str) -> Held {
        let came = Arc::new(AtomicUsize::new(0));
        let (go, wait) = mpsc::channel();
        let (count, wait) = (came.clone(), Mutex::new(wait));
        hooks::set(
            &app.store,
            Arc::new(move |p| {
                if p == point && count.fetch_add(1, SeqCst) == 0 {
                    let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(20));
                }
                false
            }),
        );
        Held { came, go }
    }

    async fn reached(&self, n: usize) {
        for _ in 0..2000 {
            if self.came.load(SeqCst) >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the search never came to the point {n} times");
    }

    fn go(&self) {
        let _ = self.go.send(());
    }
}

#[tokio::test]
async fn saves_go_through_while_a_file_is_being_read_for_a_search() {
    let w = World::new().await;
    std::fs::write(w.app.store.full("cy/List.txt"), "old").unwrap();
    let list = w.ids()["cy/List.txt"].clone();
    let held = Held::at(&w.app, "read");
    let search = w.start("bob", ASK);
    held.reached(1).await;
    let save = tokio::time::timeout(Duration::from_secs(10), w.go("cy", "PUT", &format!("/api/files/{list}"), b"new".to_vec())).await;
    // Somebody else's search isn't held up either.
    let other = tokio::time::timeout(Duration::from_secs(10), w.go("ann", "GET", ASK, vec![])).await;
    held.go();
    assert_eq!(save.expect("the save waited for the search").status, 200);
    assert_eq!(hits(&other.expect("another person's search waited")), vec![w.id.clone()]);
    assert_eq!(hits(&search.await.unwrap()), vec![w.id.clone()]);
}

#[tokio::test]
async fn nothing_changed_gives_the_hit() {
    let w = World::new().await;
    assert_eq!(hits(&w.answer_after("bob", async {}).await), vec![w.id.clone()]);
}

#[tokio::test]
async fn a_file_no_longer_shared_gives_no_hit() {
    let w = World::new().await;
    nothing(&w.answer_after("bob", async { w.show_to(&[]) }).await, 200);
}

#[tokio::test]
async fn a_file_moved_meanwhile_gives_no_hit() {
    let w = World::new().await;
    std::fs::create_dir_all(w.app.store.full("ann/Private")).unwrap();
    let to = format!("/api/files/{}/move?folder=ann%2FPrivate", w.id);
    let change = async { assert_eq!(w.go("ann", "POST", &to, vec![]).await.status, 200) };
    nothing(&w.answer_after("bob", change).await, 200);
}

#[tokio::test]
async fn a_file_put_in_the_bin_gives_no_hit() {
    let w = World::new().await;
    let change = async { assert_eq!(w.go("ann", "DELETE", &format!("/api/files/{}", w.id), vec![]).await.status, 200) };
    nothing(&w.answer_after("bob", change).await, 200);
}

/// Only pictures go into Locked by the app; whatever its list names is hidden the same way.
#[tokio::test]
async fn a_locked_file_gives_no_hit() {
    let w = World::new().await;
    let change = async {
        std::fs::write(w.app.store.meta().join("locked.json"), json!({"files": {&w.id: "ann"}}).to_string()).unwrap();
        mounts::expire_files_stamp(&w.app.store);
    };
    nothing(&w.answer_after("bob", change).await, 200);
}

#[tokio::test]
async fn a_removed_account_is_told_nothing() {
    let w = World::new().await;
    let change = async { assert_eq!(w.go("boss", "DELETE", "/api/users?username=bob", vec![]).await.status, 200) };
    nothing(&w.answer_after("bob", change).await, 401);
}

#[tokio::test]
async fn somebody_signed_out_meanwhile_is_told_nothing() {
    let w = World::new().await;
    let change = async { assert_eq!(w.go("bob", "POST", "/api/logout", vec![]).await.status, 200) };
    nothing(&w.answer_after("bob", change).await, 401);
}

/// An owner of the server sees everybody's files; one who no longer is, theirs only: in this answer, and
/// in the next ones (the kept view of what they see is not the owner's).
#[tokio::test]
async fn a_former_server_owner_finds_only_their_own() {
    let w = World::new().await;
    auth::set_owner_by_group(&w.app.store, "cy", true).unwrap();
    assert_eq!(hits(&w.go("cy", "GET", ASK, vec![]).await), vec![w.id.clone()], "as an owner");
    let change = async {
        auth::set_owner_by_group(&w.app.store, "cy", false).unwrap();
    };
    nothing(&w.answer_after("cy", change).await, 200);
    nothing(&w.go("cy", "GET", ASK, vec![]).await, 200);
    assert_eq!(w.go("cy", "GET", &format!("/api/files/{}", w.id), vec![]).await.status, 403);
}

/// The kept view of what a person sees is made for them as they were: an owner, or not.
#[tokio::test]
async fn a_view_made_for_an_owner_is_not_used_for_the_same_person_as_no_owner() {
    let w = World::new().await;
    let cy = auth::users(&w.app.store).into_iter().find(|u| u.username == "cy").unwrap();
    let as_owner = auth::User { owner: true, ..cy.clone() };
    assert!(sharing::Access::cached(&w.app.store, true, Some(&as_owner), false).file_listed(&w.id));
    assert!(!sharing::Access::cached(&w.app.store, true, Some(&cy), false).file_listed(&w.id));
}

/// A part ends when its time is over, but never before one file was looked at; all parts give what one
/// whole search gives.
#[tokio::test]
async fn the_parts_together_are_the_whole_search() {
    let w = World::new().await;
    for n in 0..6 {
        let word = if n % 2 == 0 { "kangaroo" } else { "wombat" };
        std::fs::write(w.app.store.full(&format!("ann/{n}.txt")), format!("a {word} here")).unwrap();
        std::fs::write(w.app.store.full(&format!("cy/{n}.txt")), "cy's own kangaroo").unwrap();
    }
    w.ids();
    let whole = hits(&w.go("ann", "GET", ASK, vec![]).await);
    assert_eq!(whole.len(), 4);
    hooks::set(&w.app.store, Arc::new(|p| p == "part"));
    assert_eq!(hits(&w.go("ann", "GET", ASK, vec![]).await), whole, "a page that knows no parts gets the whole answer");
    let (mut found, mut after, mut parts) = (Vec::new(), String::new(), 0);
    loop {
        let g = w.go("ann", "GET", &format!("{ASK}&part=1&after={after}"), vec![]).await;
        assert_eq!(g.status, 200);
        assert!(hits(&g).len() <= 1, "one file at a time: {:?}", g.json);
        found.extend(hits(&g));
        parts += 1;
        match g.json["next"].as_str() {
            Some(next) => assert!(next > after.as_str(), "every part goes on"),
            None => break,
        }
        after = g.json["next"].as_str().unwrap().to_string();
        assert!(!w.ids().iter().any(|(p, id)| p.starts_with("cy/") && *id == after), "no id of a file ann can't see");
    }
    assert_eq!((found, parts), (whole, 7));
}

/// One search at a time per person, also when the page that asked first has gone.
#[tokio::test]
async fn one_search_at_a_time_per_person() {
    let w = World::new().await;
    let held = Held::at(&w.app, "read");
    let gone = w.start("bob", ASK);
    held.reached(1).await;
    gone.abort();
    let _ = gone.await;
    let second = w.start("bob", ASK);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(held.came.load(SeqCst), 1, "the second search began beside the first");
    held.go();
    assert_eq!(hits(&second.await.unwrap()), vec![w.id.clone()]);
}

/// With sign-in off nobody has a name: everybody shares one turn, and finds everything.
#[tokio::test]
async fn with_sign_in_off_everybody_shares_one_turn() {
    let app = crate::tests::app(false);
    docx(&app.store.full("Plan.docx"), &["A kangaroo in the plan"]);
    app.store.synced_index().unwrap();
    let held = Held::at(&app, "read");
    let ask = |ip: &'static str| {
        let app = app.clone();
        tokio::spawn(async move { send(&app, ip, "GET", ASK, "", &[], vec![]).await })
    };
    let first = ask("10.1.1.1");
    held.reached(1).await;
    let second = ask("10.1.1.2");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(held.came.load(SeqCst), 1);
    held.go();
    assert_eq!((hits(&first.await.unwrap()).len(), hits(&second.await.unwrap()).len()), (1, 1));
}

/// A file that could not be read is counted, and read again by the next search.
#[tokio::test]
async fn a_file_that_could_not_be_read_is_said_and_tried_again() {
    let w = World::new().await;
    hooks::set(&w.app.store, Arc::new(|p| p == "read"));
    let g = w.go("bob", "GET", ASK, vec![]).await;
    assert_eq!((g.status, hits(&g).len(), g.json["unread"].clone()), (200, 0, json!(1)), "{:?}", g.json);
    hooks::set(&w.app.store, Arc::new(|_| false));
    let g = w.go("bob", "GET", ASK, vec![]).await;
    assert_eq!((hits(&g), g.json["unread"].clone()), (vec![w.id.clone()], Value::Null));
}

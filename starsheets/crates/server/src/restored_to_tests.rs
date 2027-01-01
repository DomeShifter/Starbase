//! Restoring one person's files (`POST /api/backup/restore`): into whose files they go, and that the
//! answer says so (`to`).

use super::*;

const DAY: i64 = 24 * 60 * 60;

fn now() -> i64 {
    crate::store::now() as i64
}

/// `who`'s account was made at this second (`None`: its record doesn't say).
fn made(w: &World, who: &str, at: Option<i64>) {
    let path = w.app.store.meta().join("users.json");
    let mut all = w.app.store.try_load_json(&path).unwrap();
    let users = all.get_mut("users").and_then(Value::as_array_mut).unwrap();
    let user = users.iter_mut().find(|u| u["username"] == *who).expect("an account").as_object_mut().unwrap();
    match at {
        Some(at) => user.insert("created".into(), json!(at)),
        None => user.remove("created"),
    };
    w.app.store.save_json(&path, &Value::Object(all)).unwrap();
}

/// The list of removed accounts, as it is on the disk.
fn removed(w: &World, list: &[u8]) {
    std::fs::write(w.app.store.meta().join("retired.json"), list).unwrap();
}

/// The server's owner restores `whose` files: they go to `to`, and the answer says so.
async fn goes_to(w: &World, id: &str, whose: &str, to: &str, when: &str) {
    given(w, id, whose, None, to, when).await;
}

/// [`goes_to`], where the request also says whom to `give` them to.
async fn given(w: &World, id: &str, whose: &str, give: Option<&str>, to: &str, when: &str) {
    let mut body = json!({"id": id, "whose": whose});
    if let Some(name) = give {
        body["give"] = json!(name);
    }
    let r = restore(w, &w.boss, body).await;
    let folder = restored(&r);
    assert_eq!(folder.split('/').next(), Some(to), "{when}: {folder}");
    assert_eq!(folder.contains(&format!("({whose})")), to != whose, "{when}: named after whose they are: {folder}");
    assert_eq!(r.json["to"], json!(to), "{when}: the answer says it: {}", r.json);
    assert_eq!(r.json["yours"], json!(to == w.boss_is), "{when}: {}", r.json);
}

/// Whether the list of backups says that the owner chooses who gets `who`'s files.
async fn to_choose(w: &World, who: &str) -> bool {
    let list = boss_gets(w, "/api/backup/list").await.json;
    list[0]["choose"].as_array().is_some_and(|names| names.contains(&json!(who)))
}

#[tokio::test]
async fn a_persons_files_go_back_to_them() {
    let w = world().await;
    made(&w, "ann", Some(now() - DAY));
    let id = backed_up(&w, vec![]).await;
    goes_to(&w, &id, "ann", "ann", "an account from before the backup").await;
    // A name that was free once, long before.
    removed(&w, json!({"ann": (now() - 2 * DAY) * 1000}).to_string().as_bytes());
    goes_to(&w, &id, "ann", "ann", "removed and made again before the backup").await;
    assert!(!to_choose(&w, "ann").await, "nothing to choose");
    given(&w, &id, "ann", Some(&w.boss_is), "ann", "a choice nobody was asked for").await;
}

/// The name is listed as removed first; when a later step fails the account is still there.
#[tokio::test]
async fn an_account_whose_removal_didnt_finish_keeps_its_files() {
    let w = world().await;
    made(&w, "ann", Some(now() - DAY));
    let id = backed_up(&w, vec![]).await;
    removed(&w, json!({"ann": (now() + DAY) * 1000}).to_string().as_bytes());
    goes_to(&w, &id, "ann", "ann", "listed as removed, and still there").await;
    removed(&w, b"[broken");
    goes_to(&w, &id, "ann", "ann", "its own date is enough").await;
}

#[tokio::test]
async fn after_a_removal_they_go_to_who_restores() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    let r = w.ask("DELETE", "/api/users?username=ann", &w.boss, vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    goes_to(&w, &id, "ann", &w.boss_is, "no account").await;
    let r = boss_posts(&w, "/api/users", json!({"username": "ann", "name": "Ann", "password": "annannpassword2"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    std::fs::create_dir_all(w.app.store.full("ann")).unwrap();
    made(&w, "ann", Some(now() + DAY));
    goes_to(&w, &id, "ann", &w.boss_is, "a new account").await;
    assert!(!to_choose(&w, "ann").await, "no choice is offered");
    given(&w, &id, "ann", Some("ann"), &w.boss_is, "nor taken").await;
    assert!(!below(&w, "ann").iter().any(|p| p.starts_with("Restored")), "nor anything beside it");
}

/// The account is newer than the backup and no removal is listed: a server that was made anew.
#[tokio::test]
async fn the_owner_says_who_gets_them_when_the_account_is_newer() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    made(&w, "ann", Some(now() - DAY));
    assert!(!to_choose(&w, "ann").await, "control: an older account");
    made(&w, "ann", Some(now() + DAY));
    made(&w, &w.boss_is, Some(now() + DAY));
    assert!(to_choose(&w, "ann").await, "the list says that there is a choice");
    assert!(!to_choose(&w, &w.boss_is).await, "one's own are one's own");

    given(&w, &id, "ann", Some("ann"), "ann", "to them").await;
    given(&w, &id, "ann", Some(&w.boss_is), &w.boss_is, "to who restores").await;
    goes_to(&w, &id, "ann", &w.boss_is, "a page that doesn't ask").await;
    given(&w, &id, "ann", Some("cy"), &w.boss_is, "to somebody else").await;
}

#[tokio::test]
async fn a_name_that_cant_be_decided_leaves_them_with_who_restores() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    made(&w, "ann", Some(now() + DAY));
    removed(&w, b"[broken");
    given(&w, &id, "ann", Some("ann"), &w.boss_is, "newer, and the list of removed accounts can't be read").await;
    assert!(!to_choose(&w, "ann").await);
    made(&w, "ann", None);
    given(&w, &id, "ann", Some("ann"), &w.boss_is, "no date, and the list can't be read").await;
}

/// An account whose record has no date: the list of removed accounts decides.
#[tokio::test]
async fn without_a_date_the_list_of_removed_accounts_decides() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    for date in [None, Some(0)] {
        made(&w, "ann", date);
        removed(&w, b"{}");
        goes_to(&w, &id, "ann", "ann", "never removed").await;
        removed(&w, json!({"ann": (now() - DAY) * 1000}).to_string().as_bytes());
        goes_to(&w, &id, "ann", "ann", "removed before the backup").await;
        removed(&w, json!({"ann": (now() + DAY) * 1000}).to_string().as_bytes());
        given(&w, &id, "ann", Some("ann"), &w.boss_is, "removed later than the backup").await;
    }
}

/// The accounts say who somebody is, by the exact name; not what lies on the disk.
#[tokio::test]
async fn a_name_goes_by_the_accounts_and_not_by_the_folders() {
    let w = world().await;
    made(&w, "ann", Some(now() - DAY));
    for folder in ["Ann", "Elsewhere"] {
        std::fs::create_dir_all(w.app.store.full(folder)).unwrap();
        std::fs::write(w.app.store.full(folder).join("In.csv"), b"a\n").unwrap();
    }
    let id = backed_up(&w, vec![]).await;
    given(&w, &id, "Ann", Some("Ann"), &w.boss_is, "a folder that is nobody's account, but for a capital").await;
    given(&w, &id, "Elsewhere", Some("Elsewhere"), &w.boss_is, "a folder that is nobody's account").await;
    std::fs::remove_dir_all(w.app.store.full("ann")).unwrap();
    goes_to(&w, &id, "ann", "ann", "an account without a folder").await;
}

/// One's own files, and everyone's: a folder per person, whatever the accounts' dates are.
#[tokio::test]
async fn ones_own_and_everyones_go_to_who_restores() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    made(&w, "ann", Some(now() + DAY));
    made(&w, &w.boss_is, Some(now() + DAY));
    goes_to(&w, &id, &w.boss_is, &w.boss_is, "one's own").await;
    let r = restore(&w, &w.boss, json!({"id": id, "whose": "", "give": "ann"})).await;
    let folder = restored(&r);
    assert!(folder.starts_with(&format!("{}/", w.boss_is)) && folder.ends_with("(everyone)"), "{}", r.json);
    assert_eq!(r.json["to"], json!(w.boss_is), "{}", r.json);
    assert!(below(&w, folder).contains(&"ann/Box/Beach.csv".to_string()), "each person's apart, under their name");
}

/// A shared drive's files go back into the drive: nobody's own files, so no name.
#[tokio::test]
async fn a_drives_files_go_back_into_the_drive() {
    let w = world().await;
    let id = backed_up(&w, vec![]).await;
    let r = restore(&w, &w.ann, json!({"id": id, "whose": format!("+{}", w.drive), "give": "ann"})).await;
    assert!(restored(&r).starts_with(&format!("+{}/", w.drive)), "{}", r.json);
    assert_eq!(r.json.get("to"), Some(&Value::Null), "{}", r.json);
}

//! Card 640: who gets the copy of a file that was moved away by hand, with accounts on; and how often a
//! missing file is looked for.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use starsheets_sync::ToClient;

use super::*;
use crate::Shared;
use crate::live::stop::Stopped;
use crate::live::tests::{Tab, edit, holds, join_as, next, take_applied};
use crate::live_drives_tests::{account, open, set, team, upload, user};
use crate::tests::{cookie_of, owned, post, send};

const LONG: Duration = Duration::from_secs(60);
const COPY: &str = "Starbase Sheets copy";
const TYPED: &str = "ZZTYPED";

struct World {
    app: Shared,
    ip: String,
    boss: String,
    ann: String,
    /// Plan.csv in ann's "Team", which bob may edit and everybody with an account may read by its link.
    file: String,
}

async fn world() -> World {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    for n in ["bob", "dan"] {
        account(&app, &ip, &boss, n).await;
    }
    for f in ["Team", "Private"] {
        assert!(post(&app, &ip, &format!("/api/folders?path=ann&name={f}"), &ann, json!({})).await.status < 300);
    }
    share(&app, &ip, &ann, json!({"people": {"bob": "edit"}, "link": "view"})).await;
    let file = upload(&app, &ip, &ann, "ann/Team", "Plan.csv").await;
    upload(&app, &ip, &ann, "ann/Team", "Other.csv").await;
    World { app, ip, boss, ann, file }
}

async fn share(app: &Shared, ip: &str, ann: &str, what: Value) {
    let r = post(app, ip, "/api/folders/sharing?path=ann%2FTeam", ann, what).await;
    assert_eq!(r.status, 200, "sharing: {}", r.json);
}

fn types(app: &Shared, file: &str, t: &mut Tab, text: &str) {
    edit(app, file, t, "cell.set", json!({"cell": "C1", "input": text}));
    take_applied(t);
}

/// Before it is opened: the file has [`TYPED`] in it, for [`made_by_nobody`].
fn typed_before(w: &World) {
    std::fs::write(w.app.store.full("ann/Team/Plan.csv"), format!("a,1,{TYPED}\n")).unwrap();
}

/// A change nobody is known to have made.
fn made_by_nobody(w: &World) {
    w.app.rooms.add_sheets(&w.app, &w.file, "x.csv".into(), b"1,2\n".to_vec(), String::new()).unwrap();
}

fn by_hand(app: &Shared, from: &str, to: &str) {
    std::fs::rename(app.store.full(from), app.store.full(to)).unwrap();
}

/// Every copy on the disk, wherever it is.
fn copies(app: &Shared) -> Vec<String> {
    fn walk(app: &Shared, dir: &str, all: &mut Vec<String>) {
        for e in std::fs::read_dir(app.store.full(dir)).unwrap().flatten() {
            let path = crate::store::join(dir, &e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(app, &path, all);
            } else if path.contains(COPY) {
                all.push(path);
            }
        }
    }
    let mut all = Vec::new();
    walk(app, "", &mut all);
    all
}

/// Stops the server: the one copy lies at the top of `who`'s own files and holds what was typed.
fn stop_gives(app: &Shared, who: &str) -> String {
    assert_eq!(app.rooms.stop(app, LONG), Stopped { copied: 1, ..Stopped::default() });
    let kept = copies(app);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(crate::store::parent_of(&kept[0]), who, "{kept:?}");
    assert!(holds("copy.xlsx", &std::fs::read(app.store.full(&kept[0])).unwrap(), TYPED), "what was typed");
    let log = std::fs::read_to_string(app.store.meta().join("log.txt")).unwrap();
    assert!(log.contains(&format!("are kept in {}", kept[0])), "the server's log says where");
    kept[0].clone()
}

fn no_copy(app: &Shared) {
    assert_eq!(app.rooms.stop(app, LONG), Stopped { lost: 1, ..Stopped::default() });
    assert_eq!(copies(app), Vec::<String>::new());
}

async fn sign_in(app: &Shared, ip: &str, name: &str) -> String {
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

/// `name` finds the copy in no list and opens it in no way; `mine` (whose it is) does both.
async fn only_for(w: &World, kept: &str, mine: &str, others: &[&str]) {
    let shared = crate::sharing::Access::new(&w.app.store, true, Some(&user(&w.app, "dan"))).folder_role("ann/Team") > crate::sharing::Role::None;
    let id = w.app.store.synced_index().unwrap().into_iter().find(|(_, p)| p == kept).expect("the copy has an id").0;
    for (name, may) in others.iter().map(|n| (*n, false)).chain([(mine, true)]) {
        let who = if name == "boss" { w.boss.clone() } else { sign_in(&w.app, &w.ip, name).await };
        let get = |uri: String| {
            let who = who.clone();
            async move { send(&w.app, &w.ip, "GET", &uri, &who, &[], vec![]).await }
        };
        let list = String::from_utf8_lossy(&get("/api/files".into()).await.bytes).into_owned();
        assert_eq!(list.contains(COPY) || list.contains(&id), may, "{name}: the list, which search reads too");
        assert_eq!(get(format!("/api/files/{id}")).await.status == 200, may, "{name}: open by id");
        assert_eq!(get(format!("/api/zip?files={id}")).await.status == 200, may, "{name}: zip by id");
        let role = crate::live::live_role(&w.app, Some(&user(&w.app, name)), &id).unwrap();
        assert_eq!(role > crate::sharing::Role::None, may, "{name}: live");
        // The shared folder as a whole (names are plain text in a zip).
        let zip = get("/api/zip?folders=ann%2FTeam".into()).await;
        let zip = String::from_utf8_lossy(&zip.bytes).into_owned();
        assert!(zip.contains("Other.csv") || !matches!(name, "ann" | "bob") || !shared, "{name}: control");
        assert!(!zip.contains(COPY), "{name}: zip of the shared folder");
    }
    let signed_out = send(&w.app, &w.ip, "GET", &format!("/api/files/{id}"), "", &[], vec![]).await;
    assert_ne!(signed_out.status, 200);
    assert_ne!(crate::publiclink::describe(&w.app.store, &id)["on"], json!(true), "no public link");
}

/// ann moved it from the shared folder to a private one by hand: bob gets nothing of what she typed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_files_copy_is_for_who_typed_last_only() {
    for seen in [false, true] {
        let w = world().await;
        let (mut a, mut b) = (open(&w.app, "ann", &w.file, "a1"), open(&w.app, "bob", &w.file, "b1"));
        types(&w.app, &w.file, &mut a, TYPED);
        by_hand(&w.app, "ann/Team/Plan.csv", "ann/Private/Plan.csv");
        if seen {
            while !matches!(next(&mut b), ToClient::NoAccess { text } if text == GONE) {}
        }
        let kept = stop_gives(&w.app, "ann");
        only_for(&w, &kept, "ann", &["bob", "dan"]).await;
        // bob hears nothing of where it is.
        while let Ok(m) = b.rx.try_recv() {
            assert!(!m.contains(COPY), "{m}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_files_copy_goes_to_bob_when_he_typed_last() {
    let w = world().await;
    let (mut a, mut b) = (open(&w.app, "ann", &w.file, "a1"), open(&w.app, "bob", &w.file, "b1"));
    types(&w.app, &w.file, &mut a, "first");
    assert!(matches!(next(&mut b), ToClient::Applied { .. }));
    types(&w.app, &w.file, &mut b, TYPED);
    by_hand(&w.app, "ann/Team/Plan.csv", "ann/Private/Plan.csv");
    let kept = stop_gives(&w.app, "bob");
    // ann owns the file, but not what bob keeps in his own files.
    only_for(&w, &kept, "bob", &["ann", "dan"]).await;
}

/// bob typed last, but may not change the file any more, or has no account any more: it is ann's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_files_copy_goes_to_its_owner_when_the_right_ended() {
    for gone in ["the share", "the account"] {
        let w = world().await;
        let mut b = open(&w.app, "bob", &w.file, "b1");
        types(&w.app, &w.file, &mut b, TYPED);
        by_hand(&w.app, "ann/Team/Plan.csv", "ann/Private/Plan.csv");
        if gone == "the share" {
            share(&w.app, &w.ip, &w.ann, json!({"people": {"bob": "remove"}, "link": "none"})).await;
        } else {
            let r = send(&w.app, &w.ip, "DELETE", "/api/users?username=bob", &w.boss, &[], vec![]).await;
            assert_eq!(r.status, 200, "{}", r.json);
        }
        let kept = stop_gives(&w.app, "ann");
        only_for(&w, &kept, "ann", if gone == "the share" { &["bob", "dan"] } else { &["dan"] }).await;
    }
}

/// The account is removed and its name given to somebody new: that person gets nothing of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_files_copy_never_goes_to_a_new_account_of_the_same_name() {
    for (who, to) in [("bob", "ann"), ("ann", "boss"), ("ann, not known as editor", "boss")] {
        let w = world().await;
        let name = &who[..3];
        if who != name {
            typed_before(&w);
        }
        let mut t = open(&w.app, name, &w.file, "t1");
        if who == name {
            types(&w.app, &w.file, &mut t, TYPED);
        } else {
            made_by_nobody(&w);
        }
        by_hand(&w.app, "ann/Team/Plan.csv", "Plan.csv");
        let r = send(&w.app, &w.ip, "DELETE", &format!("/api/users?username={name}"), &w.boss, &[], vec![]).await;
        assert_eq!(r.status, 200, "{}", r.json);
        account(&w.app, &w.ip, &w.boss, name).await;
        if name == "bob" {
            share(&w.app, &w.ip, &w.ann, json!({"people": {"bob": "edit"}})).await;
        } else {
            std::fs::create_dir_all(w.app.store.full("ann")).unwrap();
        }
        let kept = stop_gives(&w.app, to);
        if to == "ann" {
            only_for(&w, &kept, to, &["bob", "dan"]).await;
        } else {
            only_for(&w, &kept, to, &["ann", "bob", "dan"]).await;
        }
    }
}

/// Who may change the file can't be read at the stop: once, it is read again; else who typed last gets it, as
/// long as that is the same account. Never Starbase's owner, who may have no right to it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_read_at_the_stop_gives_the_copy_to_nobody_else() {
    for always in [false, true] {
        let (app, ip, ann, id, file) = team().await;
        upload(&app, &ip, &ann, &format!("+{id}"), "Other.csv").await;
        let mut b = open(&app, "bob", &file, "b1");
        types(&app, &file, &mut b, TYPED);
        by_hand(&app, &format!("+{id}/Plan.csv"), "ann/Plan.csv");
        let rules = app.store.meta().join("sharing.json");
        crate::store::fail_read_anywhere(&rules, if always { usize::MAX } else { 0 });
        let left = app.rooms.stop(&app, LONG);
        crate::store::end_fail_anywhere(&rules);
        assert_eq!(left, Stopped { copied: 1, ..Stopped::default() });
        let kept = copies(&app);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(crate::store::parent_of(&kept[0]), "bob", "always: {always}");
    }
}

/// Stops while the read of `record` after the next `ok` ones fails (`usize::MAX`: every one): in whose own files
/// the one copy is, and whether that read came. No copy: "nobody".
fn stop_unread(app: &Shared, record: &std::path::Path, ok: usize) -> (String, bool) {
    crate::store::fail_read_anywhere(record, ok);
    app.rooms.stop(app, LONG);
    let came = crate::store::end_fail_anywhere(record);
    let kept = copies(app);
    assert!(kept.len() < 2, "{kept:?}");
    (kept.first().map_or_else(|| "nobody".into(), |k| crate::store::parent_of(k)), came)
}

/// bob typed last in ann's shared folder, and the file was moved away by hand; `ended`: his share ended after it.
async fn bob_typed(ended: bool) -> World {
    let w = world().await;
    let mut b = open(&w.app, "bob", &w.file, "b1");
    types(&w.app, &w.file, &mut b, TYPED);
    by_hand(&w.app, "ann/Team/Plan.csv", "ann/Private/Plan.csv");
    if ended {
        share(&w.app, &w.ip, &w.ann, json!({"people": {"bob": "remove"}, "link": "none"})).await;
    }
    w
}

/// The same in a shared drive; `ended`: he was taken out of it after it. The app and the drive's folder.
async fn bob_typed_in_a_drive(ended: bool) -> (Shared, String) {
    let (app, ip, ann, id, file) = team().await;
    let drive = format!("+{id}");
    upload(&app, &ip, &ann, &drive, "Other.csv").await;
    let mut b = open(&app, "bob", &file, "b1");
    types(&app, &file, &mut b, TYPED);
    by_hand(&app, &format!("{drive}/Plan.csv"), "ann/Plan.csv");
    if ended {
        set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
    }
    (app, drive)
}

/// The same in a shared folder, where the right itself is in what can't be read: the editor counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folders_sharing_that_stays_unreadable_leaves_the_copy_to_the_editor() {
    let w = bob_typed(false).await;
    let rules = w.app.store.meta().join("sharing.json");
    assert_eq!(stop_unread(&w.app, &rules, usize::MAX).0, "bob");
}

/// One failed read is no answer, whichever it is: read again, it says that bob's right has ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_read_of_a_folders_sharing_is_made_again() {
    let mut all_read = false;
    for ok in 0..12 {
        let w = bob_typed(true).await;
        let (who, came) = stop_unread(&w.app, &w.app.store.meta().join("sharing.json"), ok);
        assert_eq!(who, "ann", "read {ok} failed: {came}");
        if !came {
            all_read = ok > 0;
            break;
        }
    }
    assert!(all_read, "every read of it failed once");
}

/// No open spreadsheet is in Locked: a damaged list of locked pictures says nothing about who may have it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_list_of_locked_pictures_gives_an_ended_share_no_copy() {
    for (ended, to) in [(true, "ann"), (false, "bob")] {
        let w = bob_typed(ended).await;
        std::fs::write(w.app.store.meta().join("locked.json"), "{").unwrap();
        let view = crate::sharing::Access::new(&w.app.store, true, Some(&user(&w.app, "bob")));
        assert!(view.cannot_tell("no such file"), "control: the list can't be read");
        stop_gives(&w.app, to);
    }
}

/// A drive's record, or the list of removed accounts, can't be read: once, it is read again; else the member who
/// typed last gets the copy, not Starbase's owner.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_drives_record_that_cant_be_read_makes_no_member_an_outsider() {
    let record = |app: &Shared, drive: &str, name: &str| {
        if name == "retired.json" { app.store.meta().join(name) } else { app.store.full(drive).join(name) }
    };
    for name in [crate::drives::RECORD, "retired.json"] {
        let (app, drive) = bob_typed_in_a_drive(false).await;
        assert_eq!(stop_unread(&app, &record(&app, &drive, name), usize::MAX).0, "bob", "{name}: never readable");
        for (ended, to) in [(false, "bob"), (true, "boss")] {
            let mut all_read = false;
            for ok in 0..40 {
                let (app, drive) = bob_typed_in_a_drive(ended).await;
                let (who, came) = stop_unread(&app, &record(&app, &drive, name), ok);
                assert_eq!(who, to, "{name}: read {ok} failed: {came}");
                if !came {
                    all_read = ok > 0;
                    break;
                }
            }
            assert!(all_read, "{name}: every read of it failed once");
        }
    }
}

/// The list of who may only look at a server folder is the one that gives more when it can't be read: once, it is
/// read again. ann typed, and may only look since; so the copy is not hers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_read_of_who_may_only_look_lets_nobody_change() {
    let mut all_read = false;
    for ok in 0..20 {
        let w = world().await;
        let store = &w.app.store;
        let linked = format!("ann/{}/Media", crate::mounts::DIRECTORY);
        std::fs::create_dir_all(store.full(&linked)).unwrap();
        let key = crate::mounts::account_key(store, &user(&w.app, "ann")).unwrap();
        store.save_json(&store.meta().join("mounts.json"), &json!({ key: { "mm": linked } })).unwrap();
        crate::mounts::fake_mount(store, &linked);
        for f in ["Plan.csv", "Other.csv"] {
            std::fs::write(store.full(&linked).join(f), "a,1\n").unwrap();
        }
        let file = store.give_id(&format!("{linked}/Plan.csv"));
        let mut a = open(&w.app, "ann", &file, "a1");
        types(&w.app, &file, &mut a, TYPED);
        by_hand(&w.app, &format!("{linked}/Plan.csv"), "ann/Private/Plan.csv");
        let looks = store.meta().join("mount-access.json");
        store.save_json(&looks, &json!({ linked: { "ann": "view" } })).unwrap();
        let (who, came) = stop_unread(&w.app, &looks, ok);
        assert_eq!(who, "boss", "read {ok} failed: {came}");
        if !came {
            all_read = ok > 0;
            break;
        }
    }
    assert!(all_read, "every read of it failed once");
}

/// The whole drive is gone, its record with it: nobody can tell who was in it, so it is not "bob was not".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_drive_that_is_gone_leaves_the_copy_to_who_typed_last() {
    for how in ["the folder", "the record", "a damaged record"] {
        let (app, drive) = bob_typed_in_a_drive(false).await;
        let (folder, record) = (app.store.full(&drive), app.store.full(&drive).join(crate::drives::RECORD));
        match how {
            "the folder" => std::fs::remove_dir_all(folder).unwrap(),
            "the record" => std::fs::remove_file(record).unwrap(),
            _ => std::fs::write(record, "{").unwrap(),
        }
        stop_gives(&app, "bob");
    }
}

/// The list of accounts can't be read: once, it is read again, for who typed last, for whose space it was and for
/// Starbase's owner; else who typed last gets the copy. It is never lost for that.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_of_accounts_that_cant_be_read_loses_no_copy() {
    // Every look reads the disk, so each of them can fail.
    let unkept = |app: &Shared| {
        let users = app.store.meta().join("users.json");
        crate::store::UNKEPT.lock().unwrap().insert(users.clone());
        users
    };
    let w = bob_typed(false).await;
    assert_eq!(stop_unread(&w.app, &unkept(&w.app), usize::MAX).0, "bob", "never readable");
    for to in ["bob", "ann", "boss"] {
        let mut all_read = false;
        for ok in 0..80 {
            let app = if to == "boss" { bob_typed_in_a_drive(true).await.0 } else { bob_typed(to == "ann").await.app };
            let (who, came) = stop_unread(&app, &unkept(&app), ok);
            assert_eq!(who, to, "read {ok} failed: {came}");
            if !came {
                all_read = ok > 0;
                break;
            }
        }
        assert!(all_read, "{to}: every read of it failed once");
    }
}

/// Two files of the same name go at one stop, and the name a copy would get is taken: three files, none lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copies_of_two_files_at_one_stop_write_over_nothing() {
    let w = world().await;
    let second = upload(&w.app, &w.ip, &w.ann, "ann/Private", "Plan.csv").await;
    upload(&w.app, &w.ip, &w.ann, "ann/Private", "Other.csv").await;
    let (mut a, mut b) = (open(&w.app, "ann", &w.file, "a1"), open(&w.app, "ann", &second, "a2"));
    types(&w.app, &w.file, &mut a, "one");
    types(&w.app, &second, &mut b, "two");
    by_hand(&w.app, "ann/Team/Plan.csv", "ann/Plan 1.csv");
    by_hand(&w.app, "ann/Private/Plan.csv", "ann/Plan 2.csv");
    let now = crate::store::readable_stamp();
    let taken = w.app.store.full(&format!("ann/Plan ({COPY} {now}).xlsx"));
    std::fs::write(&taken, "somebody's").unwrap();
    assert_eq!(w.app.rooms.stop(&w.app, LONG), Stopped { copied: 2, ..Stopped::default() });
    assert_eq!(std::fs::read(&taken).unwrap(), b"somebody's");
    let kept: Vec<_> = copies(&w.app).into_iter().map(|p| w.app.store.full(&p)).filter(|p| *p != taken).collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    for text in ["one", "two"] {
        assert_eq!(kept.iter().filter(|p| holds("copy.xlsx", &std::fs::read(p).unwrap(), text)).count(), 1, "{text}");
    }
}

/// Nobody known typed last (a change the server made): the account it was with.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_files_copy_goes_to_its_owner_when_nobody_is_known() {
    let w = world().await;
    typed_before(&w);
    let _a = open(&w.app, "ann", &w.file, "a1");
    made_by_nobody(&w);
    by_hand(&w.app, "ann/Team/Plan.csv", "ann/Private/Plan.csv");
    let kept = stop_gives(&w.app, "ann");
    only_for(&w, &kept, "ann", &["bob", "dan"]).await;
}

/// Out of a shared drive: who typed last while a member, else Starbase's owner; never the drive.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_of_a_file_from_a_drive_never_lands_in_it() {
    for member in [true, false] {
        let (app, ip, ann, id, file) = team().await;
        upload(&app, &ip, &ann, &format!("+{id}"), "Other.csv").await;
        let mut b = open(&app, "bob", &file, "b1");
        types(&app, &file, &mut b, TYPED);
        by_hand(&app, &format!("+{id}/Plan.csv"), "ann/Plan.csv");
        if !member {
            set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
        }
        stop_gives(&app, if member { "bob" } else { "boss" });
    }
}

/// Out of a server folder: the account that has it; never the folder, which others may have too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_of_a_file_from_a_server_folder_never_lands_in_it() {
    let w = world().await;
    let linked = format!("ann/{}/Media", crate::mounts::DIRECTORY);
    std::fs::create_dir_all(w.app.store.full(&linked)).unwrap();
    let key = crate::mounts::account_key(&w.app.store, &user(&w.app, "ann")).unwrap();
    w.app.store.save_json(&w.app.store.meta().join("mounts.json"), &json!({ key: { "mm": linked } })).unwrap();
    crate::mounts::fake_mount(&w.app.store, &linked);
    let path = format!("{linked}/Plan.csv");
    for f in [&path, &format!("{linked}/Other.csv")] {
        std::fs::write(w.app.store.full(f), "a,1\n").unwrap();
    }
    let file = w.app.store.give_id(&path);
    let mut a = open(&w.app, "ann", &file, "a1");
    types(&w.app, &file, &mut a, TYPED);
    by_hand(&w.app, &path, "ann/Private/Plan.csv");
    let kept = stop_gives(&w.app, "ann");
    only_for(&w, &kept, "ann", &["bob", "dan"]).await;
}

/// The own top folder can't be used: no copy at all, not one somewhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_copy_when_the_own_top_folder_cant_be_used() {
    for how in ["not writable", "not there"] {
        let w = world().await;
        let mut b = open(&w.app, "bob", &w.file, "b1");
        types(&w.app, &w.file, &mut b, TYPED);
        by_hand(&w.app, "ann/Team/Plan.csv", "ann/Private/Plan.csv");
        let top = w.app.store.full("bob");
        if how == "not there" {
            let _ = std::fs::remove_dir_all(&top);
            no_copy(&w.app);
        } else {
            std::fs::create_dir_all(&top).unwrap();
            crate::live::COPY_FAILS.lock().unwrap().push(top.clone());
            no_copy(&w.app);
            crate::live::COPY_FAILS.lock().unwrap().retain(|d| d != &top);
        }
    }
}

#[test]
fn an_own_top_folder_that_dropped_out_takes_no_copy() {
    let root = crate::testapp::temp_folder("starsheets-own-top");
    let s = crate::store::Store { root: root.clone(), keep: 2, spaces: true };
    for d in ["ann/Sub", "bob", "cy"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("ann/Sub/a.csv"), "a").unwrap();
    std::fs::write(root.join("cy/c.csv"), "c").unwrap();
    s.synced_index().unwrap();
    assert_eq!(s.own_top("ann").as_deref(), Some("ann"));
    assert_eq!(s.own_top("bob").as_deref(), Some("bob"), "nothing in it, and nothing known of it");
    std::fs::rename(root.join("ann/Sub"), root.with_extension("away")).unwrap();
    assert_eq!(s.own_top("ann"), None, "it shows nothing, but had a file");
    std::os::unix::fs::symlink(root.join("cy"), root.join("dan")).unwrap();
    for no in ["", "dan", "eve", "cy/c.csv"] {
        assert_eq!(s.own_top(no), None, "{no}");
    }
    let _ = std::fs::remove_dir_all(root.with_extension("away"));
    let _ = std::fs::remove_dir_all(root);
}

/// Only the person whose own files they are hears the name.
#[test]
fn where_a_copy_is_only_its_owner_hears() {
    let u = |name: &str| crate::auth::User { username: name.into(), name: name.into(), colour: String::new(), owner: false, id: String::new() };
    let kept = Kept { name: "Plan copy.xlsx".into(), folder: "ann".into(), place: Where::Own("ann".into()), version: None, own: None };
    assert_eq!(kept.said_to(Some(&u("ann"))), "kept in \u{201c}Plan copy.xlsx\u{201d} at the top of your own files");
    for other in [Some(&u("bob")), None] {
        assert_eq!(kept.said_to(other), "kept in the own files of the person who typed last, or of the owner");
    }
}

/// How often the missing file `id` was looked for.
fn looked(id: &str) -> usize {
    LOOKED.lock().unwrap_or_else(|e| e.into_inner()).get(id).copied().unwrap_or_default()
}

/// Until look `n` was counted. A look counts itself before it looks for the file, so the one before it is over then.
#[track_caller]
fn wait_for_look(id: &str, n: usize) {
    let end = Instant::now() + Duration::from_secs(60);
    while looked(id) < n {
        assert!(Instant::now() < end, "{} looks, not {n}", looked(id));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Back while the look for it fails: that look doesn't count, so the next check looks again.
#[test]
fn a_look_that_failed_when_the_file_was_back_is_made_again_soon() {
    let (app, _, dir) = crate::live::tests::app();
    std::fs::create_dir_all(dir.join("Up/Old")).unwrap();
    std::fs::write(dir.join("Up/Old/t.csv"), "a,b\n1,2\n").unwrap();
    let id = app.store.synced_index().unwrap().into_iter().find(|(_, p)| p == "Up/Old/t.csv").unwrap().0;
    let mut a = join_as(&app, &id, "a", "a", None, true);
    types(&app, &id, &mut a, TYPED);
    std::fs::rename(dir.join("Up/Old"), dir.with_extension("away")).unwrap();
    while !matches!(next(&mut a), ToClient::Moved { away: true, .. }) {}
    wait_for_look(&id, 3);
    let missing = app.store.meta().join("missing.json");
    {
        // Under the store lock: a check halfway has read the record already, and would find the file.
        let _g = app.lock.lock().unwrap();
        crate::store::fail_read_anywhere(&missing, usize::MAX);
        std::fs::rename(dir.with_extension("away"), dir.join("Up/Old")).unwrap();
    }
    // Two, so that the first of them is over.
    wait_for_look(&id, looked(&id) + 2);
    crate::store::end_fail_anywhere(&missing);
    let readable = Instant::now();
    while !matches!(next(&mut a), ToClient::Saved { .. }) {}
    assert!(readable.elapsed() < Duration::from_secs(5), "{:?}", readable.elapsed());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_missing_file_is_looked_for_less_and_less_often() {
    let start = Instant::now();
    let mut l = Looks::default();
    assert!(l.due(start), "the first look");
    // Tenths of a second here, seconds on a server.
    for wait in [10u64, 30, 60, 120, 300, 300] {
        l.missed(start);
        let after = |t: u64| start + Duration::from_millis(t * 100);
        assert!(!l.due(after(wait - 1)) && l.due(after(wait)), "{wait}");
    }
    l.typed();
    assert!(l.due(start + Duration::from_secs(1)), "somebody typed");
    assert!(!l.due(start + Duration::from_millis(900)), "but not at every key");
}

/// In a room: few looks while it is away, one at once when somebody types, and saved at once when it is back.
#[test]
fn a_room_whose_file_is_away_looks_when_somebody_types_or_it_is_back() {
    let (app, _, dir) = crate::live::tests::app();
    std::fs::create_dir_all(dir.join("Up/Old")).unwrap();
    std::fs::write(dir.join("Up/Old/t.csv"), "a,b\n1,2\n").unwrap();
    let id = app.store.synced_index().unwrap().into_iter().find(|(_, p)| p == "Up/Old/t.csv").unwrap().0;
    let mut a = join_as(&app, &id, "a", "a", None, true);
    types(&app, &id, &mut a, "one");
    std::fs::rename(dir.join("Up/Old"), dir.with_extension("away")).unwrap();
    while !matches!(next(&mut a), ToClient::Moved { binned: true, away: true, .. }) {}
    // Looks at 0, 1 and 4 s; the next would come at 10 s.
    wait_for_look(&id, 3);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(looked(&id), 3, "it waits longer now");
    let typed = Instant::now();
    types(&app, &id, &mut a, TYPED);
    while looked(&id) < 4 {
        assert!(typed.elapsed() < Duration::from_secs(3), "typing makes it look");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::rename(dir.with_extension("away"), dir.join("Up/Old")).unwrap();
    let back = Instant::now();
    while !matches!(next(&mut a), ToClient::Saved { .. }) {}
    assert!(back.elapsed() < Duration::from_secs(8), "saved soon after it is back: {:?}", back.elapsed());
    assert!(holds("t.csv", &std::fs::read(dir.join("Up/Old/t.csv")).unwrap(), TYPED));
    let _ = std::fs::remove_dir_all(dir);
}

/// P.csv in ann's "Private", which bob may edit and nobody else sees; he may not open the folder. `sheets`: it is a
/// workbook with two sheets, as an older Starbase could leave one.
async fn only_the_file(w: &World, sheets: bool) -> String {
    let id = upload(&w.app, &w.ip, &w.ann, "ann/Private", "P.csv").await;
    let r = post(&w.app, &w.ip, &format!("/api/files/{id}/sharing"), &w.ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    if sheets {
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("home.insertSheet", json!({"name": "Two"})).unwrap();
        let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "x.xlsx").unwrap();
        std::fs::write(w.app.store.full("ann/Private/P.csv"), bytes).unwrap();
    }
    id
}

/// What the tab is told about the copy.
fn told(t: &mut Tab) -> String {
    loop {
        if let ToClient::Message { text } | ToClient::NotSaved { why: text } = next(t) {
            return text;
        }
    }
}

fn holds_word(app: &Shared, path: &str, word: &str) -> bool {
    let (wb, _) = gridcraft_engine::io::open_bytes("x.xlsx", &std::fs::read(app.store.full(path)).unwrap()).unwrap();
    let at = |c: &str| gridcraft_engine::core::CellRef::parse(c).unwrap();
    wb.sheets.iter().any(|s| ["C1", "C2", "C3"].iter().any(|c| s.value(at(c)).to_text().is_ok_and(|t| t == word)))
}

/// bob has only the file: his copy lies in his own files, where nobody else sees it. The copy beside the file stays, for
/// ann, who may have typed too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_is_where_who_typed_can_open_it() {
    for sheets in [false, true] {
        let w = world().await;
        let id = only_the_file(&w, sheets).await;
        let (mut a, mut b) = (open(&w.app, "ann", &id, "a1"), open(&w.app, "bob", &id, "b1"));
        edit(&w.app, &id, &mut b, "cell.set", json!({"cell": "C1", "input": TYPED}));
        if !sheets {
            edit(&w.app, &id, &mut b, "home.insertSheet", json!({"name": "Two"}));
        }
        let (anns, bobs) = (told(&mut a), told(&mut b));
        let kept = copies(&w.app);
        let at = |folder: &str| kept.iter().find(|p| crate::store::parent_of(p) == folder).unwrap_or_else(|| panic!("{folder}: {kept:?}")).clone();
        assert_eq!(kept.len(), 2, "{kept:?}");
        let (mine, beside) = (at("bob"), at("ann/Private"));
        assert!(holds_word(&w.app, &mine, TYPED) && holds_word(&w.app, &beside, TYPED));
        assert!(bobs.contains("at the top of your own files") && !bobs.contains("Private"), "{bobs}");
        assert!(anns.contains("in the same folder") && !anns.contains("bob"), "{anns}");
        // Two copies lie about, so each is looked for by its own id.
        for (kept, whose) in [(&mine, "bob"), (&beside, "ann")] {
            let id = w.app.store.synced_index().unwrap().into_iter().find(|(_, p)| p == kept).expect("the copy has an id").0;
            for name in ["ann", "bob", "dan"] {
                let (who, may) = (sign_in(&w.app, &w.ip, name).await, name == whose);
                let list = send(&w.app, &w.ip, "GET", "/api/files", &who, &[], vec![]).await;
                assert_eq!(String::from_utf8_lossy(&list.bytes).contains(&id), may, "{kept}: {name}: the list");
                for uri in [format!("/api/files/{id}"), format!("/api/zip?files={id}")] {
                    assert_eq!(send(&w.app, &w.ip, "GET", &uri, &who, &[], vec![]).await.status == 200, may, "{kept}: {name}: {uri}");
                }
                let role = crate::live::live_role(&w.app, Some(&user(&w.app, name)), &id).unwrap();
                assert_eq!(role > crate::sharing::Role::None, may, "{kept}: {name}: live");
            }
        }
    }
}

/// One copy, beside the file, when who typed may open the folder; whoever else has the file gets none.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_is_only_beside_the_file_for_who_may_open_its_folder() {
    let w = world().await;
    let private = only_the_file(&w, false).await;
    for (who, id, folder) in [("ann", &private, "ann/Private"), ("bob", &w.file, "ann/Team")] {
        let before = copies(&w.app);
        let mut t = open(&w.app, who, id, "t1");
        let _other = open(&w.app, if who == "ann" { "bob" } else { "ann" }, id, "o1");
        edit(&w.app, id, &mut t, "home.insertSheet", json!({"name": "Two"}));
        let said = told(&mut t);
        assert!(said.contains("in the same folder"), "{who}: {said}");
        let new: Vec<_> = copies(&w.app).into_iter().filter(|c| !before.contains(c)).collect();
        assert_eq!(new.iter().map(|c| crate::store::parent_of(c)).collect::<Vec<_>>(), [folder], "{who}");
    }
}

/// bob's account is removed and his name given to somebody new, who may open the file too: no copy for that person.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_own_copy_never_goes_to_a_new_account_of_the_same_name() {
    let w = world().await;
    let id = only_the_file(&w, true).await;
    let (mut a, mut b) = (open(&w.app, "ann", &id, "a1"), open(&w.app, "bob", &id, "b1"));
    edit(&w.app, &id, &mut b, "cell.set", json!({"cell": "C1", "input": TYPED}));
    told(&mut a);
    assert!(copies(&w.app).iter().any(|c| crate::store::parent_of(c) == "bob"));
    let r = send(&w.app, &w.ip, "DELETE", "/api/users?username=bob", &w.boss, &[], vec![]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    account(&w.app, &w.ip, &w.boss, "bob").await;
    let r = post(&w.app, &w.ip, &format!("/api/files/{id}/sharing"), &w.ann, json!({"people": {"bob": "edit"}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    // Changed by nobody known, so who typed last is still the old bob.
    w.app.rooms.add_sheets(&w.app, &id, "x.csv".into(), b",,later\n".to_vec(), String::new()).unwrap();
    let end = Instant::now() + LONG;
    while !copies(&w.app).iter().any(|c| holds_word(&w.app, c, "later")) {
        assert!(Instant::now() < end, "it never came");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(500));
    let news: Vec<_> = copies(&w.app).into_iter().filter(|c| holds_word(&w.app, c, "later")).collect();
    assert!(news.iter().all(|c| crate::store::parent_of(c) == "ann/Private"), "{news:?}");
}

/// The copies follow the typing, bob's only while he may open the file.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn his_own_copy_gets_nothing_more_once_the_share_ended() {
    let w = world().await;
    let id = only_the_file(&w, true).await;
    let (mut a, mut b) = (open(&w.app, "ann", &id, "a1"), open(&w.app, "bob", &id, "b1"));
    edit(&w.app, &id, &mut b, "cell.set", json!({"cell": "C1", "input": TYPED}));
    told(&mut a);
    told(&mut b);
    let kept = copies(&w.app);
    let has = |folder: &str, word: &str| holds_word(&w.app, kept.iter().find(|p| crate::store::parent_of(p) == folder).unwrap(), word);
    let until = |done: &dyn Fn() -> bool| {
        let end = Instant::now() + LONG;
        while !done() {
            assert!(Instant::now() < end, "it never came");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    edit(&w.app, &id, &mut a, "cell.set", json!({"cell": "C2", "input": "both"}));
    until(&|| has("ann/Private", "both") && has("bob", "both"));
    let r = post(&w.app, &w.ip, &format!("/api/files/{id}/sharing"), &w.ann, json!({"people": {"bob": "remove"}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    edit(&w.app, &id, &mut a, "cell.set", json!({"cell": "C3", "input": "hers"}));
    until(&|| has("ann/Private", "hers"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!has("bob", "hers") && has("bob", "both"));
    assert_eq!(copies(&w.app).len(), 2);
}

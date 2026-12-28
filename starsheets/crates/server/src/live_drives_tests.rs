//! Card 303 8a: live files in shared drives. A members change, a leave or a delete through the
//! drives routes rechecks open files at once (G1); the live role is judged on where the file is
//! now, so a file moved into a drive by hand takes the drive role (G2).

use serde_json::{Value, json};

use super::*;
use crate::live::tests::{Tab, edit, join_as, next_but_saved as next};
use crate::tests::{cookie_of, owned, post, send};
use starsheets_sync::ToClient;

pub(crate) async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

pub(crate) async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) {
    let version = send(app, ip, "GET", &format!("/api/drives/{id}"), who, &[], vec![]).await.json["version"].clone();
    let body = serde_json::to_vec(&json!({"members": members, "version": version})).unwrap();
    let r = send(app, ip, "PUT", &format!("/api/drives/{id}/members"), who, &[], body).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
}

pub(crate) async fn upload(app: &Shared, ip: &str, who: &str, folder: &str, name: &str) -> String {
    let folder = folder.replace('+', "%2B").replace('/', "%2F");
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={folder}"), who, &[], b"a,1\n".to_vec()).await;
    assert_eq!(up.status, 201, "upload {name}: {}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

pub(crate) fn user(app: &Shared, name: &str) -> auth::User {
    auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap()
}

/// What joining decides for `name`: the id it would act on, then the live role there.
fn join_role(app: &Shared, name: &str, file: &str) -> sharing::Role {
    let u = user(app, name);
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    let seen = sharing::seen_id(&app.store, true, Some(&u), file);
    live::live_role(app, Some(&u), &seen).expect("everything can be read")
}

/// Joins as the live socket does: the role from `live_role`, can_edit from that.
pub(crate) fn open(app: &Shared, name: &str, file: &str, tab: &str) -> Tab {
    let role = join_role(app, name, file);
    assert_ne!(role, sharing::Role::None, "{name} may open it");
    join_as(app, file, tab, tab, Some(user(app, name)), role >= sharing::Role::Edit)
}

fn ended(t: &mut Tab) -> bool {
    for _ in 0..200 {
        if matches!(t.rx.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// ann (Manager), bob (Editor), cy (Viewer) in "Team"; dan is in nothing. A sheet in the drive.
pub(crate) async fn team() -> (Shared, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    for n in ["bob", "cy", "dan"] {
        account(&app, &ip, &boss, n).await;
    }
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": "Team"})).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["cy", "viewer"]])).await;
    let file = upload(&app, &ip, &ann, &format!("+{id}"), "Plan.csv").await;
    (app, ip, ann, id, file)
}

// (1) A Viewer joins a drive sheet view-only; a change is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_drive_viewer_joins_view_only() {
    let (app, _ip, _, _, file) = team().await;
    assert_eq!(join_role(&app, "cy", &file), sharing::Role::View);
    let mut c = open(&app, "cy", &file, "c1");
    edit(&app, &file, &mut c, "cell.set", json!({"cell": "A1", "input": "x"}));
    assert!(matches!(next(&mut c), ToClient::Rejected { .. }));
}

// (2) The Manager makes the Editor a Viewer: the open file says so at once, before any edit
// the tab sends next (the periodic check alone came after that edit: fails before G1).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_demoted_editor_goes_view_only_at_once() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cy", "viewer"]])).await;
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    match next(&mut b) {
        ToClient::Welcome { can_edit, .. } => assert!(!can_edit),
        m => panic!("expected the view-only file first, got {m:?}"),
    }
    assert!(matches!(next(&mut b), ToClient::Rejected { .. }), "the next change is refused");
}

// (3) A member taken off the list is told and the connection ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_member_is_closed_at_once() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    assert!(matches!(next(&mut b), ToClient::NoAccess { .. }), "told before the edit is taken");
    assert!(ended(&mut b), "the connection is ended");
}

// (3b) An account is removed, but something of theirs can't be put away (here: the file of their
// own albums): the answer says so, and what they have open is closed at once all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_account_is_closed_at_once_also_when_not_all_is_put_away() {
    let (app, ip, _, _, file) = team().await;
    let boss = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "boss", "password": "bosspassword"})).await);
    let hex: String = "bob".bytes().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(app.store.meta().join(format!("albums-{hex}.json/x"))).unwrap();
    let mut b = open(&app, "bob", &file, "b1");
    let r = send(&app, &ip, "DELETE", "/api/users?username=bob", &boss, &[], vec![]).await;
    assert!(r.status == 400 && r.json["error"].as_str().unwrap().contains("may not all be put away"), "control: {}", r.json);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    assert!(matches!(next(&mut b), ToClient::NoAccess { .. }), "told before the edit is taken");
    assert!(ended(&mut b), "the connection is ended");
}

// (4) A member who leaves through the leave route is closed too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_who_leaves_is_closed() {
    let (app, ip, _, id, file) = team().await;
    let bob = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "bob", "password": "bobpassword1"})).await);
    let mut b = open(&app, "bob", &file, "b1");
    let r = post(&app, &ip, &format!("/api/drives/{id}/leave"), &bob, json!({})).await;
    assert_eq!(r.status, 200, "leave: {}", r.json);
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    assert!(matches!(next(&mut b), ToClient::NoAccess { .. }));
    assert!(ended(&mut b));
}

// (5) dan's sheet moved into the drive by hand (the index still has dan's path): dan, open in
// it, loses it at the next check (fails before: the old path's Owner role was kept) and can't
// join again; in the drive the Editor edits and the Viewer views.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_moved_in_by_hand_takes_the_drive_roles() {
    let (app, ip, _, id, _) = team().await;
    let dan = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "dan", "password": "danpassword1"})).await);
    let fid = upload(&app, &ip, &dan, "dan", "Mine.csv").await;
    let mut d = open(&app, "dan", &fid, "d1");
    std::fs::rename(app.store.full("dan/Mine.csv"), app.store.full(&format!("+{id}/Mine.csv"))).unwrap();
    assert_eq!(app.store.index().get(&fid).map(String::as_str), Some("dan/Mine.csv"), "the index is stale");
    app.rooms.recheck_access();
    assert!(matches!(next(&mut d), ToClient::NoAccess { .. }), "dan is not in the drive");
    assert!(ended(&mut d));
    assert_eq!(join_role(&app, "dan", &fid), sharing::Role::None);
    // A move by hand gives the file a new id in its new place (store::reconcile); the old one
    // names nothing now. In the drive the new id is judged by the drive roles.
    let at = format!("+{id}/Mine.csv");
    let new = app.store.index().iter().find(|(_, p)| **p == at).map(|(k, _)| k.clone()).expect("an id in the drive");
    assert_ne!(new, fid);
    for (who, role) in [("dan", sharing::Role::None), ("bob", sharing::Role::Edit), ("cy", sharing::Role::View)] {
        assert_eq!(join_role(&app, who, &new), role, "{who}");
        assert_eq!(join_role(&app, who, &fid), sharing::Role::None, "{who}: the old id");
    }
}

// (6) Someone in no drive, and the server owner who isn't a member, get what a made-up id gets.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn non_members_join_as_for_a_missing_file() {
    let (app, _ip, _, _, file) = team().await;
    assert_eq!(join_role(&app, "dan", &file), sharing::Role::None);
    let owner = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
    assert_eq!(join_role(&app, &owner, &file), join_role(&app, &owner, "madeup00"), "same as a missing file");
}

fn place_test(file: &str) -> (usize, usize, bool) {
    live::PLACE_TEST.lock().unwrap().get(file).copied().unwrap_or_default()
}

/// Polls until `cond` holds (at most 20 s): rooms recheck on their own thread.
fn wait_for(mut cond: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < end {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

// (7, data review S1) Three people in the room: every recheck looks up the file's place ONCE,
// not once per person (each look-up may walk the store when the path is gone).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recheck_finds_the_place_once_for_the_whole_room() {
    let (app, _ip, _, _, file) = team().await;
    let _a = open(&app, "ann", &file, "a1");
    let _b = open(&app, "bob", &file, "b1");
    let _c = open(&app, "cy", &file, "c1");
    app.rooms.recheck_access();
    assert!(wait_for(|| place_test(&file).0 >= 3), "the room rechecked");
    let (rechecks, looks, _) = place_test(&file);
    assert!(looks <= rechecks, "one look-up per recheck, not per person: {looks} look-ups for {rechecks} rechecks");
}

// (8, data review S2) Reading the file's place fails during a recheck (a NAS hiccup): the Editor
// keeps editing, and the next recheck decides. A real removal still cuts off at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_read_error_in_a_recheck_keeps_the_editor() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = true;
    let before = place_test(&file).1;
    app.rooms.recheck_access();
    assert!(wait_for(|| place_test(&file).1 >= before + 2), "rechecks ran while the place could not be read");
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    let m = next(&mut b);
    assert!(matches!(m, ToClient::Applied { .. }), "still editing after a read error, got {m:?}");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = false;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A2", "input": "y"}));
    let m = next(&mut b);
    assert!(matches!(m, ToClient::NoAccess { .. }), "a removal still cuts off, got {m:?}");
    assert!(ended(&mut b));
}

// (10, data review r2 M1) The place can't be read, THEN bob is taken off the drive: removal
// wins at once (fails before: a read error kept everyone's role without looking at membership).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_removed_during_a_read_error_is_cut_off() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = true;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    let m = next(&mut b);
    assert!(matches!(m, ToClient::NoAccess { .. }), "removed during a read error: cut off, got {m:?}");
    assert!(ended(&mut b), "the connection is ended");
    assert!(place_test(&file).2, "the read error was still on");
}

// (11, data review r2 M1) A folder share taken back while the place can't be read: cut off too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_revoked_during_a_read_error_is_cut_off() {
    let (app, ip, ann, _, _) = team().await;
    assert!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Mine", &ann, &[], vec![]).await.status < 300);
    let file = upload(&app, &ip, &ann, "ann/Mine", "Own.csv").await;
    let share = |people: Value| {
        let (app, ip, ann) = (app.clone(), ip.clone(), ann.clone());
        async move {
            let r = post(&app, &ip, "/api/folders/sharing?path=ann%2FMine", &ann, json!({ "people": people })).await;
            assert_eq!(r.status, 200, "sharing: {}", r.json);
        }
    };
    share(json!({"dan": "edit"})).await;
    let mut d = open(&app, "dan", &file, "d1");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = true;
    share(json!({"dan": "remove"})).await;
    app.rooms.recheck_access();
    edit(&app, &file, &mut d, "cell.set", json!({"cell": "A1", "input": "x"}));
    let m = next(&mut d);
    assert!(matches!(m, ToClient::NoAccess { .. }), "unshared during a read error: cut off, got {m:?}");
    assert!(ended(&mut d), "the connection is ended");
    assert!(place_test(&file).2, "the read error was still on");
}

// (9, data review L4) An edit the room took just before the Editor was made a Viewer is saved.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_edit_taken_before_a_demote_is_saved() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "kept"}));
    let m = next(&mut b);
    assert!(matches!(m, ToClient::Applied { .. }), "taken, got {m:?}");
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cy", "viewer"]])).await;
    match next(&mut b) {
        ToClient::Welcome { can_edit, .. } => assert!(!can_edit),
        m => panic!("expected the view-only file, got {m:?}"),
    }
    live::tests::leave(&app, &file, "b1");
    let disk = app.store.full(&format!("+{id}/Plan.csv"));
    let saved = || std::fs::read_to_string(&disk).is_ok_and(|s| s.contains("kept"));
    assert!(wait_for(saved), "the edit is in the file: {:?}", std::fs::read_to_string(&disk));
}

// (12, card 177 follow-up, r4 SHOULD 4 / rule 13h) The held id's public link through the HTTP
// route: its folder lists empty (a dataset not mounted), a different file is made at the path,
// the old link answers "not found" and never serves the new file.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_ids_public_link_serves_nothing_over_http() {
    let (app, ip, ann, _, _) = team().await;
    assert!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Solo", &ann, &[], vec![]).await.status < 300);
    let file = upload(&app, &ip, &ann, "ann/Solo", "Only.csv").await;
    let g = post(&app, &ip, &format!("/api/files/{file}/sharing"), &ann, json!({"public": {"on": true}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let t = g.json["public"]["token"].as_str().unwrap().to_string();
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{t}/download"), "", &[], vec![]).await.status, 200, "works first");
    std::fs::remove_file(app.store.full("ann/Solo/Only.csv")).unwrap();
    store::tests::CLOCK.with(|c| c.set(Some(store::now() - 10.0)));
    let _ = app.store.synced_index().unwrap();
    store::tests::CLOCK.with(|c| c.set(None));
    std::fs::write(app.store.full("ann/Solo/Only.csv"), b"someone else's file").unwrap();
    let r = send(&app, &ip, "GET", &format!("/api/public/{t}/download"), "", &[], vec![]).await;
    assert_eq!(r.status, 404, "the held id's link is dead");
    assert!(!String::from_utf8_lossy(&r.bytes).contains("someone else"), "the new file is never served");
}

// (12b, card 303 follow-up a) bob is made a Viewer WHILE the place can't be read: the open file goes
// view-only at once, and his next change is refused (not kept as an Edit by the read error).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_demotion_during_a_read_error_goes_view_only_and_refuses_the_save() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = true;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cy", "viewer"]])).await;
    edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
    match next(&mut b) {
        ToClient::Welcome { can_edit, .. } => assert!(!can_edit, "view-only"),
        m => panic!("expected the view-only file first, got {m:?}"),
    }
    let m = next(&mut b);
    assert!(matches!(m, ToClient::Rejected { .. }), "the next change is refused, got {m:?}");
    assert!(place_test(&file).2, "the read error was still on");
    let disk = std::fs::read_to_string(app.store.full(&format!("+{id}/Plan.csv"))).unwrap();
    assert!(!disk.contains('x'), "nothing the Viewer sent was kept: {disk:?}");
}

// (13, follow-up b) Removed during a read error: removal wins, and a fresh join gets no access
// either (the room is judged on the drive records, not on the unreadable file).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_removed_during_a_read_error_has_no_access_and_cannot_join() {
    let (app, ip, ann, id, file) = team().await;
    let mut b = open(&app, "bob", &file, "b1");
    let mut c = open(&app, "cy", &file, "c1");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = true;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "viewer"]])).await;
    app.rooms.recheck_access();
    assert!(matches!(next(&mut b), ToClient::NoAccess { .. }), "bob is told");
    assert!(ended(&mut b), "bob's connection is ended");
    assert_eq!(join_role(&app, "bob", &file), sharing::Role::None, "no way back in");
    edit(&app, &file, &mut c, "cell.set", json!({"cell": "A1", "input": "y"}));
    assert!(matches!(next(&mut c), ToClient::Rejected { .. }), "cy, still a member, stays a Viewer");
    assert!(place_test(&file).2, "the read error was still on");
}

// (14, follow-up c) A link taken back during a read error cuts off who came in by it. dan is signed
// in, named on no share and in no drive: the link is all he has (with sign-in on, the socket turns
// away anyone without an account, so nobody else can come in by a link).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_revoked_during_a_read_error_stops_working() {
    let (app, ip, ann, _, _) = team().await;
    let file = upload(&app, &ip, &ann, "ann", "Open.csv").await;
    let share = |link: sharing::Role| {
        sharing::set(&app.store, sharing::Item::File(&file), &sharing::Share { people: vec![], link, ..Default::default() }).unwrap();
    };
    assert_eq!(join_role(&app, "dan", &file), sharing::Role::None, "nothing without the link");
    share(sharing::Role::Edit);
    let mut d = open(&app, "dan", &file, "d1");
    // Checked again before each change: the link holds, also while the place can't be read.
    app.rooms.recheck_access();
    edit(&app, &file, &mut d, "cell.set", json!({"cell": "A1", "input": "x"}));
    let m = next(&mut d);
    assert!(matches!(m, ToClient::Applied { .. }), "the link works first, got {m:?}");
    live::PLACE_TEST.lock().unwrap().entry(file.clone()).or_default().2 = true;
    app.rooms.recheck_access();
    edit(&app, &file, &mut d, "cell.set", json!({"cell": "A2", "input": "y"}));
    let m = next(&mut d);
    assert!(matches!(m, ToClient::Applied { .. }), "a read error alone takes nothing away, got {m:?}");
    share(sharing::Role::None);
    app.rooms.recheck_access();
    let m = next(&mut d);
    assert!(matches!(m, ToClient::NoAccess { .. }), "he is told, got {m:?}");
    assert!(ended(&mut d), "the connection is ended");
    assert!(place_test(&file).2, "the read error was still on");
}

/// What `t` was last told about who is here: "name: what they may do".
fn told_of(t: &mut Tab) -> Vec<String> {
    let mut last = Vec::new();
    while let Ok(m) = t.rx.try_recv() {
        if let ToClient::People { people, .. } = serde_json::from_str(&m).unwrap() {
            last = people.iter().map(|p| format!("{}: {}", p.username, p.can)).collect();
        }
    }
    last
}

// (15, card 661) Everybody hears what the others may do, also when it changes while they have the
// file open, without anybody joining again; and that somebody who lost it is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_changed_role_reaches_the_others() {
    let (app, ip, ann, id, file) = team().await;
    let mut a = open(&app, "ann", &file, "a1");
    let _b = open(&app, "bob", &file, "b1");
    let mut c = open(&app, "cy", &file, "c1");
    let hears = |t: &mut Tab, want: &[&str]| {
        let mut last = Vec::new();
        let ok = wait_for(|| {
            let now = told_of(t);
            if !now.is_empty() {
                last = now;
            }
            last == want
        });
        assert!(ok, "told {last:?}, not {want:?}");
    };
    hears(&mut a, &["ann: edit", "bob: edit", "cy: view"]);
    hears(&mut c, &["ann: edit", "bob: edit", "cy: view"]);
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cy", "editor"]])).await;
    hears(&mut a, &["ann: edit", "bob: view", "cy: edit"]);
    hears(&mut c, &["ann: edit", "bob: view", "cy: edit"]);
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["cy", "editor"]])).await;
    hears(&mut a, &["ann: edit", "cy: edit"]);
}

// Card 661: who may only comment can change nothing in a workbook, and is told as looking at it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_commenter_is_told_as_viewing() {
    let (app, ip, ann, _, _) = team().await;
    let file = upload(&app, &ip, &ann, "ann", "Open.csv").await;
    let share = sharing::Share { people: vec![], link: sharing::Role::Comment, ..Default::default() };
    sharing::set(&app.store, sharing::Item::File(&file), &share).unwrap();
    assert_eq!(join_role(&app, "dan", &file), sharing::Role::Comment);
    let mut a = open(&app, "ann", &file, "a1");
    let _d = open(&app, "dan", &file, "d1");
    let mut last = Vec::new();
    wait_for(|| {
        last = [last.clone(), told_of(&mut a)].into_iter().rfind(|l| !l.is_empty()).unwrap_or_default();
        last.len() == 2
    });
    assert_eq!(last, ["ann: edit", "dan: view"]);
}

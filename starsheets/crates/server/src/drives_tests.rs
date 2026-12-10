//! Shared drives, slice 1a (card 303): the drive records, `retired.json`, the `api/drives` routes
//! and the drive roles in `sharing::Access`, all through the real router (data checklist class 10).

use serde_json::{Value, json};

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn get(app: &Shared, ip: &str, uri: &str, who: &str) -> Got {
    send(app, ip, "GET", uri, who, &[], vec![]).await
}

async fn put(app: &Shared, ip: &str, uri: &str, who: &str, v: Value) -> Got {
    send(app, ip, "PUT", uri, who, &[], serde_json::to_vec(&v).unwrap()).await
}

async fn create(app: &Shared, ip: &str, who: &str, name: &str) -> Value {
    let r = post(app, ip, "/api/drives", who, json!({"name": name})).await;
    assert_eq!(r.status, 200, "create {name}: {}", r.json);
    r.json
}

fn names(g: &Got) -> Vec<String> {
    g.json["drives"].as_array().into_iter().flatten().map(|d| d["name"].as_str().unwrap_or("").to_string()).collect()
}

fn access(app: &Shared, name: &str) -> sharing::Access {
    let u = auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap();
    sharing::Access::new(&app.store, true, Some(&u))
}

fn owner_name(app: &Shared) -> String {
    auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username
}

async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) -> Got {
    let version = get(app, ip, &format!("/api/drives/{id}"), who).await.json["version"].clone();
    put(app, ip, &format!("/api/drives/{id}/members"), who, json!({"members": members, "version": version})).await
}

#[tokio::test]
async fn a_new_drive_is_listed_for_its_manager_only() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    // A forged role in the request is ignored: the maker is the Manager (T7).
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": "Team", "role": "viewer", "request_id": "r1"})).await;
    assert_eq!((r.status, r.json["role"].as_str()), (200, Some("manager")), "{}", r.json);
    let id = r.json["id"].as_str().unwrap().to_string();
    assert!(app.store.full(&format!("+{id}")).join(".drive.json").is_file());
    // The same request again makes no second drive.
    let again = post(&app, &ip, "/api/drives", &ann, json!({"name": "Team", "request_id": "r1"})).await;
    assert_eq!(again.json["id"].as_str(), Some(id.as_str()));
    let mine = get(&app, &ip, "/api/drives", &ann).await;
    assert_eq!(names(&mine), vec!["Team"]);
    assert_eq!(mine.json["drives"][0]["role"], "manager");
    // Nobody else sees it, the server owner included (D7).
    assert!(names(&get(&app, &ip, "/api/drives", &bob).await).is_empty());
    assert!(names(&get(&app, &ip, "/api/drives", &boss).await).is_empty());
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &boss).await.status, 404);
    // A second "Team" of mine gets "(2)"; a name is a label, never a path (T8).
    assert_eq!(create(&app, &ip, &ann, "Team").await["name"], "Team (2)");
    let odd = create(&app, &ip, &ann, "../x").await;
    assert_eq!(odd["name"], "../x");
    assert!(app.store.full(&format!("+{}", odd["id"].as_str().unwrap())).is_dir());
    assert!(!app.store.root.join("x").exists() && !app.store.root.parent().unwrap().join("x").exists());
    // Not signed in: sign in first, never a drive.
    assert_eq!(get(&app, &ip, "/api/drives", "").await.status, 401, "signed out");
}

#[tokio::test]
async fn a_user_named_ann_and_a_drive_named_ann_stay_separate() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let d = create(&app, &ip, &boss, "ann").await;
    let id = d["id"].as_str().unwrap();
    let space = format!("+{id}");
    assert_ne!(space, "ann");
    assert_eq!(crate::store::space_of(&format!("{space}/Plans/a.csv")), space, "D12: the drive is its own space");
    // Ann is not in the drive called "ann", and her own space is still hers.
    assert!(names(&get(&app, &ip, "/api/drives", &ann).await).is_empty());
    let a = access(&app, "ann");
    assert_eq!(a.folder_role(&space), sharing::Role::None);
    assert_eq!(a.folder_role(&format!("{space}/Plans")), sharing::Role::None);
    assert_eq!(a.folder_role("ann"), sharing::Role::Owner);
    // The owner: Manager in the drive they made, and still the owner's rights in ann's space.
    let o = access(&app, &owner_name(&app));
    assert_eq!(o.folder_role(&space), sharing::Role::Owner);
    assert_eq!(o.folder_role("ann"), sharing::Role::Owner);
}

#[tokio::test]
async fn a_retired_name_inherits_nothing_even_from_a_restored_record() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    account(&app, &ip, &boss, "bob").await;
    let id = create(&app, &ip, &ann, "Team").await["id"].as_str().unwrap().to_string();
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"]])).await.status, 200);
    let record = app.store.full(&format!("+{id}")).join(".drive.json");
    let old = std::fs::read(&record).unwrap();
    assert_eq!(access(&app, "bob").folder_role(&format!("+{id}")), sharing::Role::Edit);
    // Bob's account goes; a new account takes the name.
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=bob", &boss, &[], vec![]).await.status, 200);
    let retired: Value = serde_json::from_slice(&std::fs::read(app.store.meta().join("retired.json")).unwrap()).unwrap();
    assert!(retired["bob"].as_i64().is_some(), "{retired}");
    let bob2 = account(&app, &ip, &boss, "bob").await;
    let check = |what: &str| {
        assert_eq!(access(&app, "bob").folder_role(&format!("+{id}/Plans")), sharing::Role::None, "{what}");
    };
    check("after removal");
    assert!(names(&get(&app, &ip, "/api/drives", &bob2).await).is_empty());
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &bob2).await.status, 404);
    // The old record (bob as Editor) put back, as a snapshot restore would.
    std::fs::write(&record, &old).unwrap();
    crate::sharing::bump_access_gen(&app.store.root);
    check("after restoring the old record");
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &bob2).await.status, 404);
    let listed = get(&app, &ip, &format!("/api/drives/{id}"), &ann).await;
    assert_eq!(listed.json["members"].as_array().unwrap().len(), 1, "the old bob is not shown: {}", listed.json);
    // Added again on purpose, the new bob is a member.
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await.status, 200);
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &bob2).await.json["role"], "viewer");
    assert_eq!(access(&app, "bob").folder_role(&format!("+{id}")), sharing::Role::View);
}

#[tokio::test]
async fn only_a_manager_changes_members() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let cy = account(&app, &ip, &boss, "cy").await;
    let id = create(&app, &ip, &ann, "Team").await["id"].as_str().unwrap().to_string();
    let url = format!("/api/drives/{id}/members");
    let me = owner_name(&app);
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["cy", "viewer"], [me, "viewer"]])).await.status, 200);
    for (who, role) in [("ann", sharing::Role::Owner), ("bob", sharing::Role::Edit), ("cy", sharing::Role::View)] {
        assert_eq!(access(&app, who).folder_role(&format!("+{id}/x")), role, "{who}");
    }
    // The server owner has exactly their member role (D7), not the owner's rights.
    let o = access(&app, &me);
    assert_eq!(o.folder_role(&format!("+{id}")), sharing::Role::View);
    assert!(!o.admin_at(&format!("+{id}")));
    // Editor and Viewer can't, also with a forged role in the body (T7).
    for who in [&bob, &cy] {
        let r = set(&app, &ip, &id, who, json!([["ann", "manager"], ["bob", "manager"], ["cy", "manager"]])).await;
        assert_eq!(r.status, 403, "{}", r.json);
        let v = get(&app, &ip, &format!("/api/drives/{id}"), who).await.json["version"].clone();
        let f = put(&app, &ip, &url, who, json!({"members": [["cy", "manager"]], "version": v, "role": "manager"})).await;
        assert_eq!(f.status, 403);
    }
    // The Manager's mistakes are refused, nothing written.
    let v = get(&app, &ip, &format!("/api/drives/{id}"), &ann).await.json["version"].clone();
    for (body, code) in [
        (json!({"members": [["ann", "manager"]], "version": 999}), 409),
        (json!({"members": [["ann", "editor"]], "version": v}), 409),
        (json!({"members": [["ann", "manager"], ["bob", "owner"]], "version": v}), 400),
        (json!({"members": [["ann", "manager"], ["nobody", "viewer"]], "version": v}), 400),
        (json!({"members": [["ann", "manager"], ["bob", "viewer"], ["bob", "editor"]], "version": v}), 400),
    ] {
        assert_eq!(put(&app, &ip, &url, &ann, body.clone()).await.status, code, "{body}");
    }
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &ann).await.json["version"], v);
    // Change bob, remove cy.
    let r = set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(access(&app, "bob").folder_role(&format!("+{id}")), sharing::Role::View);
    assert_eq!(get(&app, &ip, &format!("/api/drives/{id}"), &cy).await.status, 404);
    assert_eq!(access(&app, "cy").folder_role(&format!("+{id}")), sharing::Role::None);
    assert!(names(&get(&app, &ip, "/api/drives", &cy).await).is_empty());
}

#[tokio::test]
async fn a_missing_drive_and_one_not_mine_get_the_same_answer() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let id = create(&app, &ip, &ann, "ZZDRIVE").await["id"].as_str().unwrap().to_string();
    let bytes = |g: &Got| {
        let h = |k: header::HeaderName| g.headers.get(k).map(|v| v.as_bytes().to_vec());
        (g.status, serde_json::to_vec(&g.json).unwrap(), h(header::CONTENT_TYPE), h(header::CONTENT_LENGTH))
    };
    for who in [&bob, &boss] {
        for (method, tail) in [("GET", ""), ("PUT", "/members"), ("POST", "/rename"), ("DELETE", "")] {
            let real = send(&app, &ip, method, &format!("/api/drives/{id}{tail}"), who, &[], b"{}".to_vec()).await;
            let none = send(&app, &ip, method, &format!("/api/drives/ffffffffff{tail}"), who, &[], b"{}".to_vec()).await;
            assert_eq!(bytes(&real), bytes(&none), "{method} {tail}");
            assert_eq!(real.status, 404);
            assert_eq!(real.json["error"], drives::NOT_AVAILABLE);
            assert!(!real.json.to_string().contains("ZZDRIVE") && !real.json.to_string().contains(&id));
        }
    }
    // Unavailable records give the same answer to the Manager, and are never rewritten (T8, T9).
    let record = app.store.full(&format!("+{id}")).join(".drive.json");
    std::fs::write(&record, b"{ not json").unwrap();
    let missing = get(&app, &ip, "/api/drives/ffffffffff", &ann).await;
    assert_eq!(bytes(&get(&app, &ip, &format!("/api/drives/{id}"), &ann).await), bytes(&missing));
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"]])).await.status, 404);
    assert_eq!(std::fs::read(&record).unwrap(), b"{ not json");
    assert_eq!(access(&app, "ann").folder_role(&format!("+{id}")), sharing::Role::None);
    // A drive folder that is a link is not followed.
    let other = create(&app, &ip, &ann, "Linked").await["id"].as_str().unwrap().to_string();
    let real_dir = app.store.root.join("elsewhere");
    std::fs::rename(app.store.full(&format!("+{other}")), &real_dir).unwrap();
    std::os::unix::fs::symlink(&real_dir, app.store.full(&format!("+{other}"))).unwrap();
    crate::sharing::bump_access_gen(&app.store.root);
    assert_eq!(get(&app, &ip, &format!("/api/drives/{other}"), &ann).await.status, 404);
    assert!(names(&get(&app, &ip, "/api/drives", &ann).await).is_empty());
    // An unreadable retired list: no drive is anyone's (never "nobody was retired").
    std::fs::write(app.store.meta().join("retired.json"), b"[broken").unwrap();
    assert_eq!(drives::access_roles(&app.store, "ann").len(), 0);
}

// Review M1: the name is retired before anything else; a retired list that can't be written stops
// the removal and the account stays (never a removed account whose drive entries still count).
#[tokio::test]
async fn an_unwritable_retired_list_stops_the_account_removal() {
    let (app, ip, boss) = owned().await;
    account(&app, &ip, &boss, "bob").await;
    std::fs::write(app.store.meta().join("retired.json"), b"[broken").unwrap();
    let r = send(&app, &ip, "DELETE", "/api/users?username=bob", &boss, &[], vec![]).await;
    assert_ne!(r.status, 200, "removal must stop: {}", r.json);
    assert!(auth::users(&app.store).iter().any(|u| u.username == "bob"), "bob's account is still there");
}

// Review M2: a drive is never left without a Manager when its Managers' accounts go.
#[tokio::test]
async fn the_earliest_member_manages_when_the_only_manager_is_removed() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    account(&app, &ip, &boss, "cat").await;
    let id = create(&app, &ip, &ann, "Team").await["id"].as_str().unwrap().to_string();
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await.status, 200);
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"], ["cat", "viewer"]])).await.status, 200);
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200);
    let seen = get(&app, &ip, &format!("/api/drives/{id}"), &bob).await;
    assert_eq!(seen.json["role"], "manager", "bob joined first: {}", seen.json);
    assert_eq!(set(&app, &ip, &id, &bob, json!([["bob", "manager"], ["cat", "editor"]])).await.status, 200, "bob can change members");
}

#[tokio::test]
async fn the_server_owner_manages_a_drive_nobody_is_left_in() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let id = create(&app, &ip, &ann, "Team").await["id"].as_str().unwrap().to_string();
    assert_eq!(access(&app, &owner_name(&app)).folder_role(&format!("+{id}")), sharing::Role::None, "not the owner's while ann is in");
    assert_eq!(send(&app, &ip, "DELETE", "/api/users?username=ann", &boss, &[], vec![]).await.status, 200);
    assert_eq!(access(&app, &owner_name(&app)).folder_role(&format!("+{id}")), sharing::Role::Owner, "the owner manages it");
    let me = owner_name(&app);
    assert_eq!(set(&app, &ip, &id, &boss, json!([[me, "manager"]])).await.status, 200, "the owner can change members");
}

// Review M3 (lead decision, D7): the server owner lists and finds nothing inside a drive they are
// not in; a member does.
#[tokio::test]
async fn the_server_owner_lists_and_finds_nothing_in_a_drive_they_are_not_in() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let id = create(&app, &ip, &ann, "Team").await["id"].as_str().unwrap().to_string();
    let up = send(&app, &ip, "POST", &format!("/api/files?name=Zebrafile.csv&as_is=1&folder=%2B{id}"), &ann, &[], b"quokka,1\n".to_vec()).await;
    assert_eq!(up.status, 201, "ann uploads into her drive: {}", up.json);
    let found = |g: &Got| String::from_utf8_lossy(&g.bytes).contains("Zebrafile") || g.json.to_string().contains(&format!("+{id}"));
    // The member finds it (the search works).
    let hers = get(&app, &ip, "/api/content-search?q=quokka", &ann).await;
    assert_eq!(hers.json["hits"].as_array().map(Vec::len), Some(1), "ann finds her file: {}", hers.json);
    for url in ["/api/files".to_string(), format!("/api/files?folder=%2B{id}"), "/api/files?q=Zebrafile".to_string()] {
        let r = get(&app, &ip, &url, &boss).await;
        assert!(!found(&r), "owner lists the drive at {url}: {}", r.json);
    }
    let theirs = get(&app, &ip, "/api/content-search?q=quokka", &boss).await;
    assert_eq!(theirs.json["hits"].as_array().map(Vec::len), Some(0), "owner search: {}", theirs.json);
    let a = access(&app, &owner_name(&app));
    assert!(!a.folder_listed(&format!("+{id}")), "folder_listed");
    let sub = format!("+{id}/Plans");
    assert_ne!(a.shown_folder(&sub), sub, "no as-is drive path for the owner");
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    assert_eq!(crate::hidepath::shown_folder(&app.store, Some(&me), &sub), "", "live rooms show the owner nothing");
}

/// Card 303 S5: the drives list says when each drive last changed: nothing in it = `null` (shown
/// as "-"), a file in it = that file's time, and a member change is not a file change.
#[tokio::test]
async fn the_drive_summary_says_when_it_last_changed() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let id = create(&app, &ip, &ann, "Team").await["id"].as_str().unwrap().to_string();
    let listed = get(&app, &ip, "/api/drives", &ann).await;
    assert!(listed.json["drives"][0]["changed"].is_null(), "an empty drive has no date: {}", listed.json);
    assert_eq!(set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "viewer"]])).await.status, 200);
    let listed = get(&app, &ip, "/api/drives", &bob).await;
    assert!(listed.json["drives"][0]["changed"].is_null(), "adding a member is not a change to the files");
    std::fs::create_dir_all(app.store.full(&format!("+{id}")).join("Trips")).unwrap();
    let listed = get(&app, &ip, "/api/drives", &bob).await;
    assert!(listed.json["drives"][0]["changed"].as_i64().is_some_and(|t| t > 1_000_000_000), "{}", listed.json);
}

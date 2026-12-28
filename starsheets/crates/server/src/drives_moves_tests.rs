//! Shared drives, slice 2 (card 303): files moving into and out of a drive, through the real
//! router. One test per invariant (I1-I11 in the PR body's table; data checklist class 10).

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

async fn create(app: &Shared, ip: &str, who: &str, name: &str) -> String {
    let r = post(app, ip, "/api/drives", who, json!({"name": name})).await;
    assert_eq!(r.status, 200, "create {name}: {}", r.json);
    r.json["id"].as_str().unwrap().to_string()
}

async fn set(app: &Shared, ip: &str, id: &str, who: &str, members: Value) {
    let version = get(app, ip, &format!("/api/drives/{id}"), who).await.json["version"].clone();
    let r = send(
        app,
        ip,
        "PUT",
        &format!("/api/drives/{id}/members"),
        who,
        &[],
        serde_json::to_vec(&json!({"members": members, "version": version})).unwrap(),
    )
    .await;
    assert_eq!(r.status, 200, "members: {}", r.json);
}

async fn upload(app: &Shared, ip: &str, who: &str, folder: &str, name: &str) -> String {
    let up = send(app, ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), who, &[], b"a,1\n".to_vec()).await;
    assert_eq!(up.status, 201, "upload {name} to {folder}: {}", up.json);
    up.json["id"].as_str().unwrap().to_string()
}

fn enc(s: &str) -> String {
    s.replace('%', "%25").replace('+', "%2B").replace('/', "%2F").replace(' ', "%20")
}

async fn mv(app: &Shared, ip: &str, who: &str, id: &str, folder: &str) -> Got {
    send(app, ip, "POST", &format!("/api/files/{id}/move?folder={}", enc(folder)), who, &[], vec![]).await
}

fn path(app: &Shared, id: &str) -> String {
    app.store.path_of(id).unwrap().unwrap_or_default()
}

fn access(app: &Shared, name: &str) -> sharing::Access {
    let u = auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap();
    sharing::Access::new(&app.store, true, Some(&u))
}

fn owner_name(app: &Shared) -> String {
    auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username
}

/// ann (Manager), bob (Editor), cy (Viewer) in drive "Team"; dan is in nothing.
async fn team() -> (Shared, String, String, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let cy = account(&app, &ip, &boss, "cy").await;
    let dan = account(&app, &ip, &boss, "dan").await;
    let id = create(&app, &ip, &ann, "Team").await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], ["cy", "viewer"]])).await;
    (app, ip, boss, ann, bob, cy, dan, id)
}

// I1 + I2: Bob's per-file share and the public link end at move-in, and never come back.
#[tokio::test]
async fn move_in_ends_shares_and_links_for_good() {
    let (app, ip, _boss, ann, _bob, _cy, dan, id) = team().await;
    let fid = upload(&app, &ip, &ann, "ann", "Plan.csv").await;
    let sh = format!("/api/files/{fid}/sharing");
    let g = post(&app, &ip, &sh, &ann, json!({"people": {"dan": "edit"}, "public": {"on": true}})).await;
    assert_eq!(g.status, 200, "share: {}", g.json);
    let token = g.json["public"]["token"].as_str().unwrap().to_string();
    assert_eq!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "dan reads it while shared");
    assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "the link works before");
    let m = mv(&app, &ip, &ann, &fid, &format!("+{id}")).await;
    assert_eq!(m.status, 200, "ann moves her file in: {}", m.json);
    assert_eq!(path(&app, &fid), format!("+{id}/Plan.csv"));
    // Ended, not just hidden: the share records and the link are gone.
    let shares = std::fs::read_to_string(app.store.meta().join("sharing.json")).unwrap_or_default();
    assert!(!shares.contains(&fid), "move-in left the file's share record");
    assert_ne!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "old link still opens");
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "dan still reads it");
    // Out again to ann's own files: neither the share nor the link comes back.
    let out = mv(&app, &ip, &ann, &fid, "ann").await;
    assert_eq!(out.status, 200, "the Manager moves it out: {}", out.json);
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "dan's share came back");
    assert_ne!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "the old link came back");
}

// I1 + I2 for a folder: shares on the folder and on files inside it end.
#[tokio::test]
async fn a_folder_moved_in_loses_its_shares_and_is_for_members_only() {
    let (app, ip, boss, ann, bob, _cy, dan, id) = team().await;
    assert_eq!(send(&app, &ip, "POST", "/api/folders?path=ann&name=Box", &ann, &[], vec![]).await.status / 100, 2);
    let fid = upload(&app, &ip, &ann, "ann/Box", "In.csv").await;
    assert_eq!(post(&app, &ip, "/api/folders/sharing?path=ann%2FBox", &ann, json!({"people": {"dan": "view"}})).await.status, 200);
    assert_eq!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "dan reads it through the folder share");
    let m = send(&app, &ip, "POST", &format!("/api/folders/move?path=ann%2FBox&to=%2B{id}"), &ann, &[], vec![]).await;
    assert_eq!(m.status, 200, "folder in: {}", m.json);
    assert_eq!(path(&app, &fid), format!("+{id}/Box/In.csv"));
    assert_eq!(get(&app, &ip, &format!("/api/files/{fid}"), &bob).await.status, 200, "a member reads it");
    for (who, c) in [("dan", &dan), ("the server owner", &boss)] {
        let r = get(&app, &ip, &format!("/api/files/{fid}"), c).await;
        // As for a made-up id (403 for an account, 404 for the server owner): never 200.
        assert!(matches!(r.status, 403 | 404), "{who} reads a moved-in file: {}", r.status);
        assert!(!String::from_utf8_lossy(&r.bytes).contains("a,1"), "{who} gets the content");
        let shared = get(&app, &ip, "/api/files", c).await;
        assert!(!String::from_utf8_lossy(&shared.bytes).contains("In.csv"), "{who} lists it");
    }
    // I3: no "Shared with me" top nor hidepath root points into the drive, even from an old record.
    let a = access(&app, "dan");
    assert!(a.shared_roots().0.iter().chain(&a.reachable_roots().0).all(|p| !p.starts_with('+')), "roots name the drive");
}

// I3 on its own: a share record left inside a drive (as a crash could leave) is no root.
#[tokio::test]
async fn roots_skip_drive_paths() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let fid = upload(&app, &ip, &ann, &format!("+{id}"), "Left.csv").await;
    let file = app.store.meta().join("sharing.json");
    let mut all: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    all["files"][&fid] = json!({"people": {"dan": "edit"}, "link": "view"});
    std::fs::write(&file, all.to_string()).unwrap();
    sharing::bump_access_gen(&app.store.root);
    let a = access(&app, "dan");
    assert!(!a.shared_roots().1.contains(&fid), "shared_roots lists a drive file");
    assert!(!a.reachable_roots().1.contains(&fid), "reachable_roots lists a drive file");
}

// I4: only a Manager moves out, and only into their own files or another drive.
#[tokio::test]
async fn only_a_manager_moves_out_and_only_to_their_own_files() {
    let (app, ip, boss, ann, bob, _cy, _dan, id) = team().await;
    let fid = upload(&app, &ip, &bob, &format!("+{id}"), "Out.csv").await;
    let r = mv(&app, &ip, &bob, &fid, "bob").await;
    assert_eq!(r.status, 403, "an Editor moves out: {}", r.json);
    // The server owner as Manager: never into someone else's space (bob's), only their own.
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], [owner_name(&app), "manager"]])).await;
    let r = mv(&app, &ip, &boss, &fid, "bob").await;
    assert_eq!((r.status, r.json["error"].as_str()), (403, Some(sharing::DRIVE_OUT_ONLY_MINE)), "{}", r.json);
    assert_eq!(path(&app, &fid), format!("+{id}/Out.csv"), "nothing moved");
    let r = mv(&app, &ip, &ann, &fid, "ann").await;
    assert_eq!(r.status, 200, "the Manager moves it to her files: {}", r.json);
    assert_eq!(path(&app, &fid), "ann/Out.csv");
    assert_eq!(get(&app, &ip, &format!("/api/files/{fid}"), &bob).await.status, 403, "bob lost it");
}

// I5: a Viewer moves nothing in or out, and uploads nothing.
#[tokio::test]
async fn a_viewer_moves_nothing() {
    let (app, ip, _boss, ann, _bob, cy, _dan, id) = team().await;
    let mine = upload(&app, &ip, &cy, "cy", "Mine.csv").await;
    assert_eq!(mv(&app, &ip, &cy, &mine, &format!("+{id}")).await.status, 403, "viewer moves in");
    let theirs = upload(&app, &ip, &ann, &format!("+{id}"), "Theirs.csv").await;
    assert_eq!(mv(&app, &ip, &cy, &theirs, "cy").await.status, 403, "viewer moves out");
    let up = send(&app, &ip, "POST", &format!("/api/files?name=v.csv&as_is=1&folder=%2B{id}"), &cy, &[], b"x".to_vec()).await;
    assert_eq!(up.status, 403, "viewer uploads");
    assert_eq!((path(&app, &mine), path(&app, &theirs)), ("cy/Mine.csv".to_string(), format!("+{id}/Theirs.csv")));
}

// I6: a name clash gets a new name; an exact name that is taken is refused.
#[tokio::test]
async fn a_move_into_a_drive_never_overwrites() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let there = upload(&app, &ip, &ann, &format!("+{id}"), "Same.csv").await;
    let mine = upload(&app, &ip, &ann, "ann", "Same.csv").await;
    let r = send(&app, &ip, "POST", &format!("/api/files/{mine}/move?folder=%2B{id}&as=Same.csv"), &ann, &[], vec![]).await;
    assert_eq!(r.status, 409, "exact name taken: {}", r.json);
    assert_eq!(mv(&app, &ip, &ann, &mine, &format!("+{id}")).await.status, 200);
    assert_eq!(path(&app, &there), format!("+{id}/Same.csv"));
    assert_eq!(path(&app, &mine), format!("+{id}/Same (2).csv"));
    assert_eq!(std::fs::read(app.store.full(&format!("+{id}/Same.csv"))).unwrap(), b"a,1\n");
}

// I7: the server owner can't move someone else's file in, nor a member a share they hold.
#[tokio::test]
async fn nobody_moves_someone_elses_file_into_a_drive() {
    let (app, ip, boss, ann, bob, _cy, dan, id) = team().await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], ["bob", "editor"], [owner_name(&app), "manager"]])).await;
    let dans = upload(&app, &ip, &dan, "dan", "Dans.csv").await;
    assert_eq!(post(&app, &ip, &format!("/api/files/{dans}/sharing"), &dan, json!({"people": {"bob": "edit"}})).await.status, 200);
    let r = mv(&app, &ip, &boss, &dans, &format!("+{id}")).await;
    assert_eq!((r.status, r.json["error"].as_str()), (403, Some(sharing::DRIVE_IN_ONLY_OWNER)), "owner bypass: {}", r.json);
    assert_eq!(mv(&app, &ip, &bob, &dans, &format!("+{id}")).await.status, 403, "an editor of the share");
    // A drive one is not in: like a folder that isn't there.
    let other = create(&app, &ip, &bob, "Bobs").await;
    let annf = upload(&app, &ip, &ann, "ann", "A.csv").await;
    assert_eq!(mv(&app, &ip, &ann, &annf, &format!("+{other}")).await.status, 403, "into a drive she is not in");
    assert_eq!((path(&app, &dans), path(&app, &annf)), ("dan/Dans.csv".to_string(), "ann/A.csv".to_string()));
    assert_eq!(get(&app, &ip, &format!("/api/files/{dans}"), &bob).await.status, 200, "dan's share on it still stands");
}

// I8: the drive's own folder and Bin never move, rename or bin.
#[tokio::test]
async fn the_drive_top_never_moves() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let top = format!("%2B{id}");
    for (m, uri) in [
        ("POST", format!("/api/folders/rename?path={top}&name=x")),
        ("DELETE", format!("/api/folders?path={top}")),
        ("POST", format!("/api/folders/move?path={top}&to=ann")),
        ("POST", format!("/api/folders/move?path={top}%2F.bin&to=ann")),
    ] {
        let r = send(&app, &ip, m, &uri, &ann, &[], vec![]).await;
        // `.bin` is refused as a bad name (400) before the drive rule (403): refused either way.
        assert!(matches!(r.status, 400 | 403), "{m} {uri}: {} {}", r.status, r.json);
    }
    let f = upload(&app, &ip, &ann, "ann", "B.csv").await;
    assert!(matches!(mv(&app, &ip, &ann, &f, &format!("+{id}/.bin")).await.status, 400 | 403), "into the drive's Bin by move");
    assert!(app.store.full(&format!("+{id}")).join(".drive.json").is_file());
}

// I9: a file moved by hand on the NAS into a drive is judged where it is now.
#[tokio::test]
async fn a_hand_move_into_a_drive_is_judged_on_its_new_path() {
    let (app, ip, boss, _ann, _bob, _cy, dan, id) = team().await;
    let f = upload(&app, &ip, &dan, "dan", "Hand.csv").await;
    let me = owner_name(&app);
    assert_eq!(get(&app, &ip, &format!("/api/files/{f}"), &boss).await.status, 200, "{me} reads it before");
    // Moved on the NAS, behind the index's back (the stored path is still dan's).
    std::fs::rename(app.store.full("dan/Hand.csv"), app.store.full(&format!("+{id}/Hand.csv"))).unwrap();
    assert_eq!(app.store.index().get(&f).map(String::as_str), Some("dan/Hand.csv"), "index lags");
    for uri in [format!("/api/files/{f}"), format!("/api/files/{f}/preview"), format!("/api/files/{f}/raw")] {
        let r = get(&app, &ip, &uri, &boss).await;
        assert!(r.status >= 400, "the server owner reads a lagging drive file at {uri}: {}", r.status);
        assert!(!String::from_utf8_lossy(&r.bytes).contains("a,1"), "content at {uri}");
    }
}

// I10: duplicates (the photos library) never hold drive pictures, for members either.
#[tokio::test]
async fn duplicates_never_see_drive_pictures() {
    let (app, ip, _boss, ann, _bob, _cy, _dan, id) = team().await;
    let a = upload(&app, &ip, &ann, &format!("+{id}"), "p.png").await;
    let a2 = upload(&app, &ip, &ann, &format!("+{id}"), "q.png").await;
    let acc = access(&app, "ann");
    let lib = crate::photos::routes::library(&app, &acc);
    assert!(!lib.ids.values().any(|v| *v == a || *v == a2), "drive pictures in the library");
}

// I11: the place route names the drive for a member, never "<id>'s files", the server owner too.
#[tokio::test]
async fn place_names_the_drive() {
    let (app, ip, boss, ann, _bob, _cy, _dan, id) = team().await;
    set(&app, &ip, &id, &ann, json!([["ann", "manager"], [owner_name(&app), "viewer"]])).await;
    assert_eq!(send(&app, &ip, "POST", &format!("/api/folders?path=%2B{id}&name=Plans"), &ann, &[], vec![]).await.status / 100, 2);
    let f = upload(&app, &ip, &ann, &format!("+{id}/Plans"), "P.csv").await;
    for c in [&ann, &boss] {
        let r = get(&app, &ip, &format!("/api/files/{f}/place"), c).await;
        assert_eq!(r.status, 200, "{}", r.json);
        assert_eq!(r.json["text"], "Team › Plans", "{}", r.json);
        assert_eq!(r.json["owner"], "Team");
        assert!(!r.json.to_string().contains("'s files"));
    }
}

/// M1 set-up: Plan.csv in ann's files, shared with dan, with a public link; a drive folder
/// +<id>/Plans that the Manager bins, so a move into it fails (need_folder 404).
async fn shared_plan_and_binned_target(app: &Shared, ip: &str, ann: &str, id: &str) -> (String, String) {
    let fid = upload(app, ip, ann, "ann", "Plan.csv").await;
    let g = post(app, ip, &format!("/api/files/{fid}/sharing"), ann, json!({"people": {"dan": "edit"}, "public": {"on": true}})).await;
    assert_eq!(g.status, 200, "share: {}", g.json);
    let token = g.json["public"]["token"].as_str().unwrap().to_string();
    assert_eq!(send(app, ip, "POST", &format!("/api/folders?path=%2B{id}&name=Plans"), ann, &[], vec![]).await.status / 100, 2, "make Plans");
    let b = send(app, ip, "DELETE", &format!("/api/folders?path=%2B{id}%2FPlans"), ann, &[], vec![]).await;
    assert_eq!(b.status / 100, 2, "bin Plans: {}", b.json);
    (fid, token)
}

async fn still_shared(app: &Shared, ip: &str, dan: &str, fid: &str, token: &str, what: &str) {
    assert_eq!(get(app, ip, &format!("/api/files/{fid}"), dan).await.status, 200, "{what}: dan lost his share");
    assert_eq!(send(app, ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "{what}: the public link is gone");
}

// M1: a move into a drive that FAILS (its folder was binned: 404) ends nothing.
#[tokio::test]
async fn a_failed_move_in_keeps_shares_and_links() {
    let (app, ip, _boss, ann, _bob, _cy, dan, id) = team().await;
    let (fid, token) = shared_plan_and_binned_target(&app, &ip, &ann, &id).await;
    let m = mv(&app, &ip, &ann, &fid, &format!("+{id}/Plans")).await;
    assert_eq!(m.status, 404, "the move into a binned folder fails: {}", m.json);
    assert_eq!(path(&app, &fid), "ann/Plan.csv");
    still_shared(&app, &ip, &dan, &fid, &token, "after a failed move-in").await;
}

// M1: the same for a batch item that fails when the job runs.
#[tokio::test]
async fn a_failed_batch_move_in_keeps_shares_and_links() {
    let (app, ip, _boss, ann, _bob, _cy, dan, id) = team().await;
    let (fid, token) = shared_plan_and_binned_target(&app, &ip, &ann, &id).await;
    let started = post(&app, &ip, "/api/files/batch", &ann, json!({"op": "move", "items": [{"id": fid, "folder": format!("+{id}/Plans")}]})).await;
    let job = started.json["job"].as_str().unwrap_or_else(|| panic!("a job: {}", started.json)).to_string();
    let mut status = Value::Null;
    for _ in 0..300 {
        status = get(&app, &ip, &format!("/api/files/batch/{job}"), &ann).await.json;
        if status["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(status["failed"].as_array().is_some_and(|f| f.iter().any(|x| x["id"] == json!(fid))), "the item failed: {status}");
    assert_eq!(path(&app, &fid), "ann/Plan.csv");
    still_shared(&app, &ip, &dan, &fid, &token, "after a failed batch move-in").await;
}

// Lead decision 10 Dec: moving in ends shares and links FOR GOOD. Undo of a move-in (the move
// back with from= and as=) moves the item home and restores no share and no link.
#[tokio::test]
async fn undo_of_a_move_in_restores_no_shares_or_links() {
    let (app, ip, _boss, ann, _bob, _cy, dan, id) = team().await;
    let fid = upload(&app, &ip, &ann, "ann", "Plan.csv").await;
    let g = post(&app, &ip, &format!("/api/files/{fid}/sharing"), &ann, json!({"people": {"dan": "edit"}, "public": {"on": true}})).await;
    let token = g.json["public"]["token"].as_str().unwrap().to_string();
    let m = mv(&app, &ip, &ann, &fid, &format!("+{id}")).await;
    assert_eq!(m.status, 200, "in: {}", m.json);
    assert!(m.json.get("ended").is_none(), "the move answer carries a restore record: {}", m.json);
    let uri = format!("/api/files/{fid}/move?folder=ann&from={}&as=Plan.csv", enc(&format!("+{id}/Plan.csv")));
    let back = send(&app, &ip, "POST", &uri, &ann, &[], vec![]).await;
    assert_eq!(back.status, 200, "undo: {}", back.json);
    assert_eq!(path(&app, &fid), "ann/Plan.csv");
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "Undo gave dan his share back");
    assert_ne!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "Undo brought the link back");
}

// M2 (round 2): a share and a link left on a drive item (as a crash between landing and ending
// could leave them) end when a Manager moves the item OUT, so they never work again.
#[tokio::test]
async fn a_stale_share_ends_when_moved_out() {
    let (app, ip, _boss, ann, _bob, _cy, dan, id) = team().await;
    let fid = upload(&app, &ip, &ann, &format!("+{id}"), "Left.csv").await;
    let file = app.store.meta().join("sharing.json");
    let mut all: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    all["files"][&fid] = json!({"people": {"dan": "edit"}, "link": "view"});
    std::fs::write(&file, all.to_string()).unwrap();
    sharing::bump_access_gen(&app.store.root);
    crate::publiclink::update(&app.store, &fid, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&app.store, &fid)["token"].as_str().unwrap_or_default().to_string();
    assert!(!token.is_empty(), "seeded link: {}", crate::publiclink::describe(&app.store, &fid));
    let out = mv(&app, &ip, &ann, &fid, "ann").await;
    assert_eq!(out.status, 200, "the Manager moves it out: {}", out.json);
    assert_eq!(path(&app, &fid), "ann/Left.csv");
    let shares = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(!shares.contains(&fid), "the stale share survived the move out");
    assert_ne!(get(&app, &ip, &format!("/api/files/{fid}"), &dan).await.status, 200, "dan reads it through the stale share");
    assert_ne!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "the stale link opens it");
}

/// M1 allow-list: every place a move LANDS (ids follow it) must call the one after-landing step,
/// found mechanically, so a new move path that skips it fails here. And the gate never ends
/// sharing (it runs before the move, outside its lock).
#[test]
fn every_move_path_calls_after_move_landed() {
    let sources = [
        ("store.rs", include_str!("store.rs")),
        ("store/batch_move.rs", include_str!("store/batch_move.rs")),
        ("store/transfer.rs", include_str!("store/transfer.rs")),
    ];
    let landed = sources
        .iter()
        .map(|(_, s)| s.matches("sharing::after_move_landed(").count() + s.matches("sharing::after_files_landed(").count())
        .sum::<usize>();
    // store.rs file move + folder move, batch_move.rs (a chunk, and one a stop cut off), transfer.rs.
    assert_eq!(landed, 5, "a move path was added or lost its after-landing step");
    let (gate, main) = (include_str!("gate.rs"), include_str!("main.rs"));
    assert!(gate.contains("a.file_move(") && gate.contains("a.drive_move("), "the reader does not see the gate");
    for src in [gate, main] {
        assert!(!src.contains("forget_within(") && !src.contains("after_move_landed("), "the gate ends sharing again");
    }
}

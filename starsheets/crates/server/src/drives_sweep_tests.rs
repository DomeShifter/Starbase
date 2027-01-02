//! Shared drives, slice 1b (card 303): the privacy sweep. A drive file named ZZDRIVESECRET, then
//! every listing/reading route, for a non-member, for the server owner who is not a member and
//! signed out: nothing may carry the secret or the drive's `+<id>`, and every "not available"
//! answer is byte-identical to a made-up id's. Through the real router (data checklist class 10).

use serde_json::json;

use super::*;
use crate::tests::{Got, cookie_of, owned, post, send};

const SECRET: &str = "ZZDRIVESECRET";

async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
    let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
    assert_eq!(made.status, 200, "make {name}: {}", made.json);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
}

async fn get(app: &Shared, ip: &str, uri: &str, who: &str) -> Got {
    send(app, ip, "GET", uri, who, &[], vec![]).await
}

/// A drive made by ann (its name carries the secret too) with one file in it.
async fn seeded() -> (Shared, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": format!("{SECRET} drive")})).await;
    assert_eq!(r.status, 200, "create: {}", r.json);
    let id = r.json["id"].as_str().unwrap().to_string();
    let up =
        send(&app, &ip, "POST", &format!("/api/files?name={SECRET}.csv&as_is=1&folder=%2B{id}"), &ann, &[], format!("{SECRET},1\n").into_bytes())
            .await;
    assert_eq!(up.status, 201, "ann uploads into her drive: {}", up.json);
    let fid = up.json["id"].as_str().unwrap().to_string();
    // The member sees it (so the routes below do carry it to someone who may see it).
    let hers = get(&app, &ip, "/api/files", &ann).await;
    assert!(String::from_utf8_lossy(&hers.bytes).contains(SECRET), "ann lists her drive file: {}", hers.json);
    (app, ip, boss, bob, id, fid)
}

/// A made-up id like `real` (same length, hex), random each run (review L2: never derived from it).
fn made_up(real: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    while out.len() < real.len() {
        out.push_str(&format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish()));
    }
    out.truncate(real.len());
    assert_ne!(out, real);
    out
}

fn leaks(g: &Got, id: &str) -> bool {
    let text = String::from_utf8_lossy(&g.bytes);
    text.contains(SECRET) || text.contains(&format!("+{id}")) || text.contains(&format!("%2B{id}"))
}

#[tokio::test]
async fn no_byte_of_a_drive_reaches_a_non_member_on_any_route() {
    let (app, ip, boss, bob, id, fid) = seeded().await;
    sweep(&app, &ip, &boss, &bob, &id, &fid).await;
}

/// Card 303 S2: the file starts in ann's own files, shared with bob by name (or by a public
/// link), and is then moved into her drive: afterwards the sweep finds nothing, as for a file
/// made in the drive. Returns the public link's token too.
async fn seeded_then_moved_in(link: bool) -> (Shared, String, String, String, String, String, String) {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let bob = account(&app, &ip, &boss, "bob").await;
    let up =
        send(&app, &ip, "POST", &format!("/api/files?name={SECRET}.csv&as_is=1&folder=ann"), &ann, &[], format!("{SECRET},1\n").into_bytes()).await;
    assert_eq!(up.status, 201, "upload: {}", up.json);
    let fid = up.json["id"].as_str().unwrap().to_string();
    let body = if link { json!({"public": {"on": true}}) } else { json!({"people": {"bob": "edit"}, "link": "view"}) };
    let sh = post(&app, &ip, &format!("/api/files/{fid}/sharing"), &ann, body).await;
    assert_eq!(sh.status, 200, "share: {}", sh.json);
    let token = sh.json["public"]["token"].as_str().unwrap_or_default().to_string();
    if link {
        assert_eq!(send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await.status, 200, "link works before");
    } else {
        assert_eq!(get(&app, &ip, &format!("/api/files/{fid}"), &bob).await.status, 200, "bob reads it before");
    }
    let r = post(&app, &ip, "/api/drives", &ann, json!({"name": format!("{SECRET} drive")})).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let m = send(&app, &ip, "POST", &format!("/api/files/{fid}/move?folder=%2B{id}"), &ann, &[], vec![]).await;
    assert_eq!(m.status, 200, "move in: {}", m.json);
    (app, ip, boss, bob, id, fid, token)
}

#[tokio::test]
async fn share_then_move_in_leaves_no_byte_for_the_old_sharee() {
    let (app, ip, boss, bob, id, fid, _) = seeded_then_moved_in(false).await;
    sweep(&app, &ip, &boss, &bob, &id, &fid).await;
}

#[tokio::test]
async fn link_then_move_in_leaves_no_byte_and_the_link_is_gone() {
    let (app, ip, boss, bob, id, fid, token) = seeded_then_moved_in(true).await;
    let r = send(&app, &ip, "GET", &format!("/api/public/{token}"), "", &[], vec![]).await;
    assert_ne!(r.status, 200, "the old public link still opens");
    assert!(!leaks(&r, &id), "the old link page names the drive");
    sweep(&app, &ip, &boss, &bob, &id, &fid).await;
}

/// The sweep itself: every route, for bob, the server owner and a signed-out caller.
async fn sweep(app: &Shared, ip: &str, boss: &str, bob: &str, id: &str, fid: &str) {
    let (app, ip, boss, bob, id, fid) = (app.clone(), ip.to_string(), boss.to_string(), bob.to_string(), id.to_string(), fid.to_string());
    let lists = [
        "/api/files".to_string(),
        format!("/api/files?folder=%2B{id}"),
        format!("/api/files?q={SECRET}"),
        format!("/api/content-search?q={SECRET}"),
        "/api/recent".into(),
        "/api/folders".into(),
        "/api/folders/sharing".into(),
        "/api/folders/live".into(),
        "/api/bin".into(),
        format!("/api/bin?space=%2B{id}"),
        // Card 303 S3: the drive Bin by `drive=` too, and its confirm summary.
        format!("/api/bin?drive={id}"),
        format!("/api/bin?drive={id}&shared=1"),
        format!("/api/bin/summary?drive={id}"),
        format!("/api/bin/summary?space=%2B{id}"),
        "/api/bin/summary".into(),
        "/api/drives".into(),
        "/api/usage".into(),
        "/api/storage".into(),
        "/api/photos".into(),
        "/api/photos/people".into(),
        "/api/photos/places".into(),
        "/api/photos/events".into(),
        format!("/api/find-path?q={SECRET}"),
        format!("/api/find-path?path=%2B{id}"),
        "/api/storage/watch".into(),
        "/api/backup".into(),
    ];
    // Review L6: an extra folder recorded inside the drive (as a restore could leave) never lists.
    let grants = app.store.meta().join("mounts.json");
    std::fs::write(&grants, json!({"ann": {"x": format!("+{id}/{}/{SECRET}", mounts::DIRECTORY)}}).to_string()).unwrap();
    for (who, cookie) in [("bob", bob.as_str()), ("the server owner", boss.as_str()), ("signed out", "")] {
        for uri in &lists {
            let r = get(&app, &ip, uri, cookie).await;
            assert!(!leaks(&r, &id), "{who} sees the drive at {uri}: {} {}", r.status, String::from_utf8_lossy(&r.bytes));
        }
        // One item's routes: the same answer as a made-up id, byte for byte.
        let (fake, fake_drive) = (made_up(&fid), made_up(&id));
        // Card 356 S3b: every GET route that takes a file id, from the access table (was a hand list).
        let table_gets: Vec<(String, String)> = crate::access_sweep_tests::file_id_routes()
            .into_iter()
            .filter(|(m, _)| m == "GET")
            .map(|(_, u)| (u.replace("{}", &fid), u.replace("{}", &fake)))
            .collect();
        for (real, made_up) in table_gets.into_iter().chain([
            (format!("/api/zip?files={fid}"), format!("/api/zip?files={fake}")),
            (format!("/api/drives/{id}"), format!("/api/drives/{fake_drive}")),
            (format!("/api/folders/sharing?path=%2B{id}"), format!("/api/folders/sharing?path=%2B{fake_drive}")),
            (format!("/api/files?folder=%2B{id}%2Fx"), format!("/api/files?folder=%2B{fake_drive}%2Fx")),
            (format!("/api/files/{fid}"), format!("/api/files/{fake}")),
        ]) {
            let a = get(&app, &ip, &real, cookie).await;
            let b = get(&app, &ip, &made_up, cookie).await;
            assert!(!leaks(&a, &id), "{who} sees the drive at {real}: {} {}", a.status, String::from_utf8_lossy(&a.bytes));
            assert_eq!((a.status, &a.bytes), (b.status, &b.bytes), "{who}: {real} answers unlike a made-up id");
            let heads = |g: &Got| g.headers.iter().filter(|(k, _)| *k != "date").map(|(k, v)| format!("{k}: {v:?}")).collect::<Vec<_>>();
            assert_eq!(heads(&a), heads(&b), "{who}: {real} sends other headers than a made-up id");
        }
        // Review M1: writes too (the server owner's gate let a made-up id through but not his
        // drive file, so the status told them apart).
        for (m, tail) in [("POST", "/rename?name=x.csv"), ("DELETE", ""), ("PUT", ""), ("POST", "/sharing")] {
            let a = send(&app, &ip, m, &format!("/api/files/{fid}{tail}"), cookie, &[], b"{}".to_vec()).await;
            let b = send(&app, &ip, m, &format!("/api/files/{fake}{tail}"), cookie, &[], b"{}".to_vec()).await;
            assert!(!leaks(&a, &id), "{who} sees the drive at {m} {tail}");
            assert_eq!((a.status, &a.bytes), (b.status, &b.bytes), "{who}: {m} /api/files/<id>{tail} answers unlike a made-up id");
        }
    }
    // Nothing above changed the drive file.
    // Review 5: ids in a JSON body, judged by the same rule (sharing::Access), every account.
    for (who, cookie) in [("bob", bob.as_str()), ("the server owner", boss.as_str()), ("signed out", "")] {
        for (uri, body) in BODY_ROUTES {
            let fake = made_up(&fid);
            let send_with = |id: &str| send(&app, &ip, "POST", uri, cookie, &[], body.replace("ID", id).into_bytes());
            let (a, b) = (send_with(&fid).await, send_with(&fake).await);
            assert!(!leaks(&a, &id), "{who} sees the drive at {uri} {body}");
            let (ta, tb) = (String::from_utf8_lossy(&a.bytes).replace(&fid, "ID"), String::from_utf8_lossy(&b.bytes).replace(&fake, "ID"));
            assert_eq!((a.status, ta), (b.status, tb), "{who}: body {uri} {body} answers unlike a made-up id");
        }
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let still = get(&app, &ip, &format!("/api/files/{fid}"), &ann).await;
    assert_eq!((still.status, String::from_utf8_lossy(&still.bytes).to_string()), (200, format!("{SECRET},1\n")), "the drive file is untouched");
    // Review L4: live rooms (spreadsheet tabs) and folder watches judge the drive as a made-up id.
    let users = auth::users(&app.store);
    for u in users.iter().filter(|u| u.owner || u.username == "bob").map(Some).chain([None]) {
        let seen = sharing::seen_id(&app.store, true, u, &fid);
        assert_ne!(seen, fid, "live join keeps the real id");
        let fake = made_up(&fid);
        assert_eq!(sharing::file_role(&app.store, true, u, &seen), sharing::file_role(&app.store, true, u, &fake), "live join role");
        let fake_drive = made_up(&id);
        assert_eq!(
            folderlive::can_see(&app.store, true, u, &format!("+{id}")),
            folderlive::can_see(&app.store, true, u, &format!("+{fake_drive}")),
            "folder watch"
        );
    }
    // Live rooms name nothing for the owner who is not in it (hidepath).
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap();
    assert_eq!(crate::hidepath::shown_folder(&app.store, Some(&me), &format!("+{id}/Plans")), "", "live rooms");
    // Review 1a Low: Access::shown_folder names no drive I am not in.
    let bob_u = auth::users(&app.store).into_iter().find(|u| u.username == "bob").unwrap();
    for u in [&me, &bob_u] {
        let a = sharing::Access::new(&app.store, true, Some(u));
        assert_eq!(a.shown_folder(&format!("+{id}/Plans")), "", "shown_folder for {}", u.username);
    }
}

#[tokio::test]
async fn nothing_inside_a_drive_can_be_shared_or_linked() {
    let (app, ip, _boss, _bob, id, fid) = seeded().await;
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    for body in [json!({"people": {"bob": "view"}}), json!({"link": "view"}), json!({"public": {"on": true}})] {
        let r = post(&app, &ip, &format!("/api/files/{fid}/sharing"), &ann, body.clone()).await;
        assert_eq!(r.status, 403, "the Manager shares {body}: {}", r.json);
        assert_eq!(r.json["error"].as_str(), Some(sharing::DRIVE_NO_SHARES), "message: {}", r.json);
        assert_eq!(sharing::DRIVE_NO_SHARES, "Files in a shared drive are shared through the drive's members");
        // Nothing was written: no share, no link, no public token.
        assert!(!sharing::get(&app.store, sharing::Item::File(&fid)).is_shared(), "a share was written for {body}");
        assert!(crate::publiclink::describe(&app.store, &fid)["token"].as_str().is_none(), "a link was written for {body}");
    }
    // A folder inside the drive goes through the same rule.
    let folder = sharing::update(&app.store, sharing::Item::Folder("x"), &format!("+{id}/Plans"), &json!({"link": "view"}), sharing::Role::Owner);
    assert_eq!(folder.map_err(|e| e.0), Err(403), "folder share in a drive");
    // An old link to a file now in a drive opens nothing.
    crate::publiclink::update(&app.store, &fid, &json!({"public": {"on": true}})).unwrap();
    let token = crate::publiclink::describe(&app.store, &fid)["token"].as_str().map(str::to_string);
    if let Some(t) = token {
        let r = get(&app, &ip, &format!("/api/public/{t}"), "").await;
        assert_eq!(r.status, 404, "old link: {}", String::from_utf8_lossy(&r.bytes));
        assert!(!leaks(&r, &id));
    } else {
        panic!("no token in {}", crate::publiclink::describe(&app.store, &fid));
    }
}

#[tokio::test]
async fn drive_pictures_never_join_a_photos_library() {
    let (app, _ip, _boss, _bob, id, _fid) = seeded().await;
    let pic = format!("+{id}/{SECRET}.png");
    for name in ["ann", "bob", "boss"] {
        let u = auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap();
        let a = sharing::Access::new(&app.store, true, Some(&u));
        assert!(!a.photo_in_library(&app.store, &pic), "{name}'s library takes a drive picture");
    }
}

/// Relay 2 (regression from the all-methods swap): a file in NO drive, in odd states (a folder in
/// its place, gone from disk), keeps its id and the stored index exactly as it was, for its owner,
/// another account and signed out, so every route answers as on main (kanbanbin's 404, not 403).
#[tokio::test]
async fn a_non_drive_file_in_odd_states_is_left_as_before() {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann").await;
    let _bob = account(&app, &ip, &boss, "bob").await;
    for (name, odd_folder) in [("odd-folder.csv", true), ("odd-gone.csv", false)] {
        let up = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &ann, &[], b"a,1\n".to_vec()).await;
        assert_eq!(up.status, 201, "upload {name}: {}", up.json);
        let fid = up.json["id"].as_str().unwrap().to_string();
        let path = app.store.full(&app.store.path_of(&fid).unwrap().unwrap());
        std::fs::remove_file(&path).unwrap();
        if odd_folder {
            std::fs::create_dir(&path).unwrap();
        }
        let before = app.store.load_index();
        let users = auth::users(&app.store);
        for u in users.iter().map(Some).chain([None]) {
            assert_eq!(sharing::seen_id(&app.store, true, u, &fid), fid, "{name}: the id is kept");
            assert!(!sharing::unseen_drive_file(&app.store, u, &fid), "{name}: not a drive file");
        }
        assert_eq!(app.store.load_index(), before, "{name}: the check leaves the stored index as it was");
        // Through the route: the owner's save is refused as before the swap, never 403.
        let r = send(&app, &ip, "PUT", &format!("/api/files/{fid}"), &ann, &[("if-match", "*")], b"a,2\n".to_vec()).await;
        assert_ne!(r.status, 403, "{name}: {} {:?}", r.status, r.json);
        if odd_folder {
            assert!(r.status == 404 || r.status == 503, "{name}: refused as on main: {}", r.status);
            assert!(path.is_dir(), "{name}: the folder is untouched");
        }
    }
}

/// Review 4: the routes that take a file id, found MECHANICALLY in the router's source, so a new
/// one fails this test until it is listed below (and so checked). Path ids: the gate arms of
/// `/api/files/<id>/..` (gate.rs) and every photos route that hands `p[2]` on (photos/routes.rs).
/// Body ids: every `json["ids"]` read in gate.rs (the batch job; a move's `items` go the same way) or main.rs.
fn enumerated() -> (usize, usize, usize) {
    let (gate, main) = (include_str!("gate.rs"), include_str!("main.rs"));
    let start = gate.find("([\"files\", id, sub @ ..], _) => {").expect("files gate");
    let end = start + gate[start..].find("([\"folders\", sub @ ..], _) => {").expect("folders gate");
    let files = gate[start..end].lines().skip(1).filter(|l| l.trim_start().starts_with("([") && l.contains("=>")).count();
    let photos = include_str!("photos/routes.rs").matches("p[2].clone()").count();
    let body = gate.matches("json[\"ids\"]").count() + main.matches("json[\"ids\"]").count();
    (files, photos, body)
}

/// Review 5: the census of body-id reads in EVERY server module (not only main.rs): each
/// `["keep"]`, `["others"]`, `["pairs"]`, `["ids"]`, `["id"]`, `["file"]` and `["files"]` outside
/// the test modules, per file. Since review 5 every such id is judged by `sharing::Access`, which
/// leaves a drive file one is not in out of one's view; this tripwire makes whoever adds or moves
/// such a read look at it (and add its route to `BODY_ROUTES` below if it takes a file id).
fn body_id_reads() -> Vec<(String, usize)> {
    const KEYS: [&str; 7] = ["[\"keep\"]", "[\"others\"]", "[\"pairs\"]", "[\"ids\"]", "[\"id\"]", "[\"file\"]", "[\"files\"]"];
    fn walk(dir: &std::path::Path, top: &std::path::Path, out: &mut Vec<(String, usize)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).expect("src").flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                walk(&path, top, out);
                continue;
            }
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "tests.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Up to the file's own inline test module (`#[cfg(test)] mod x;` lines are only declarations).
            let end = text
                .match_indices("\n#[cfg(test)]\n")
                .find(|(i, m)| {
                    text[i + m.len()..]
                        .lines()
                        .next()
                        .is_some_and(|l| (l.starts_with("mod ") || l.starts_with("pub(crate) mod tests ")) && l.trim_end().ends_with('{'))
                })
                .map_or(text.len(), |(i, _)| i);
            let n: usize = KEYS.iter().map(|k| text[..end].matches(k).count()).sum();
            if n > 0 {
                out.push((path.strip_prefix(top).unwrap().to_string_lossy().replace('\\', "/"), n));
            }
        }
    }
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    walk(&top, &top, &mut out);
    out.sort();
    out
}

#[test]
fn every_body_id_read_is_counted() {
    let pinned = [
        // 1: card 336 S4b-1 moved the library-paths arm (accounts/library.rs, `json["id"]` for an
        // Undo re-add) out of main.rs unchanged (main.rs 10 -> 9). It is a library-path entry id (the
        // caller's own mounts list), not a file id: mounts::add_path_with_options finds the entry in
        // the signed-in user's own list and a file is judged by sharing::Access as before.
        ("accounts/library.rs", 1),
        // 1: card 694 writes `["id"]`, the account's own id, into the list of people, for owners only. It reads
        // no body and names no file.
        ("accounts/people.rs", 1),
        // 4: names of lost files in the server's own notes about damaged backups (the settings file), never a
        // request body and never an id. Card 703 added one: what a mark keeps when its backup is whole again.
        // 3: one of them moved to backup_restore.rs with the restore (card 704).
        ("backup.rs", 3),
        // 2: card 379 B4 moved the backup API out of main.rs unchanged (main.rs 10 -> 8). Both read the
        // `["id"]` of a backup in the server's OWN list (backup::list): a backup's id, never a file's and
        // never from a body. One finds the backup to restore; the other (card 407 part 3b) is GET
        // backup/list for a drive's Manager, after the check that they manage a drive (sharing::Access).
        ("backup_api.rs", 2),
        // 1: moved from backup.rs as it was: the names the server's OWN marks of a damaged backup list, never a
        // request body. They only leave files out of a restore.
        ("backup_restore.rs", 1),
        ("devices.rs", 1),
        ("drives.rs", 2),
        // 3: card 379 B7 moved `gate` out of main.rs unchanged (main.rs 8 -> 5). One is the batch job's
        // `ids`, each judged there by sharing::Access; two are the route pattern `["files"]`, no body read.
        ("gate.rs", 3),
        // 10: card 336 S2 deleted takes_a_file, whose path pattern `("POST", ["files"])` was counted
        // as a `["files"]` read; it was a route pattern, never a body read.
        // (S4b-1: 9, the library-paths arm's `["id"]` read is now in accounts/library.rs.)
        // (Card 407 part 3b: 10; card 379 B4: 8, the two reads of a backup's id are in backup_api.rs; B7: 5, see gate.rs.)
        ("main.rs", 5),
        // 7: card 355 S2 shared_notebook_name reads `["id"]` of the rows shared_rows built for the
        // caller from sharing::notebooks_for (only notebooks shared with them by name), never a body.
        // 8: card 694, hand_over reads `["file"]` of the server's own notebook record of the removed person, to
        // count the notebooks that came; it opens nothing.
        ("notes.rs", 8),
        // 2: card 694, the albums of a removed account go to the owner who removes it: an album's `id` and `files`
        // in the server's own lists, never a body. Which pictures stay in is judged by sharing::Access there.
        // 3: and `files` of the server's own Bin records, to know which deleted pictures were that person's.
        ("photos/album_handover.rs", 3),
        // 9 (was 10): taking pictures out of an album is one function for both routes, in shared_albums.rs.
        // It and its Undo only touch ids the album holds, or held by its own record of what was taken out.
        // 8: the request's `files` are read in one place for both album routes (`ids_of`). What is added goes
        // through `why_not` with the caller's own sharing::Access; the removal is as above.
        // 10: `list_albums` reads the `id` of a card it has just built itself, and of that card's cover, to say
        // at which address the album is read; neither is from a body.
        ("photos/albums.rs", 10),
        ("photos/dups_keep.rs", 6),
        ("photos/export.rs", 2),
        // (was 5; see S8 below) card 319 S1b writes the stamp-checked subset back into `others`; it only narrows the
        // caller's own list, and keep_with still judges each id via look() + Protect::not_mine.
        // Card 319 S0 reads `others`+`also` in preview_now to describe every copy; each id goes through
        // look() (unreadable ones are only counted, never described; keep_merge_tests proves it with bob).
        // Card 319 S8 (#1030): 4. The stamp-checked `others` write-back went with the old Look-alikes Keep; the
        // remaining reads are the route's `keep` (judged by look()/exact_group/keep_exact) and preview's.
        ("photos/keep_merge.rs", 4),
        // 8: card 319 v3 S5 reads no request body here. 7 are `["id"]`/`["files"]` of the caller's
        // OWN albums file (albums_of(who)) to add/remove the rows this Keep moved; the files added are
        // kept copies already judged via look() + mine. 1 is a target `["id"]` from the server's own
        // undo record, and each one goes through look() + mine_ok before anything is written.
        ("photos/keep_moves.rs", 8),
        ("photos/library.rs", 2),
        ("photos/locked.rs", 1),
        // 1: card 312 Group::new reads the `["id"]` of each file in a look-alike group the SERVER just
        // built (never a request body); a page only shows/counts ids the caller's Access view still sees.
        ("photos/lookalike_cache.rs", 1),
        // (card 319 S8, #1030: lookalike_keep.rs no longer reads a body id: its `verify_keep`, the only reader
        // of `keep`/`others`, went with the old Look-alikes Keep. verify_v3 reads `bin`/`chosen`, not counted here.)
        ("photos/lookalike_route.rs", 1),
        // 1: card 45, the id of a world map to download or remove: the start of its checksum, looked up in
        // the list built into the server, for the owner only. It never names a file of a person.
        ("photos/maproute.rs", 1),
        ("photos/people.rs", 3),
        ("photos/people_merge.rs", 3),
        // 2: card 654, the list of a face's copies (GET people/ID/faces). It writes `files` into its own answer
        // and counts them there, never a body. The ids are the caller's own `vis` (people::visible), each
        // judged through sharing::Access before; a copy the caller can't see is in no list and no number.
        ("photos/people_page.rs", 2),
        ("photos/routes.rs", 2),
        // 8: card 355 S7 member_view reads `["id"]` of the OWNER'S stored album rows to find the one named by
        // the reader's own stored notice key (never a request body). It returns a name only when the reader
        // is a listed member of that album (the same member list role_in uses), else None; an unreadable
        // file is None too. It reads no picture bytes and gives out no picture id.
        // 9: the removal both album routes share (see photos/albums.rs above) writes the album's `files`.
        // 8: its own reader of a request's `files` went; it uses `ids_of` of photos/albums.rs.
        ("photos/shared_albums.rs", 8),
        // 5: the link store's own "file" field, never a request body: lookup by file, the card 303 S6
        // lists, and `live_path` (card 355 S3a folded the two copies in serve_for/the unlock check into
        // it, 6 -> 5). It only finds the path after the token lookup; no byte is read before the expiry,
        // password and View-only checks, which run on every request.
        // +2, card 694 (removing an account, owners only): `rec["files"]`, the ids in the server's own Bin
        // records of that person, and `v["file"]`, to count which of their links work. Neither is from a body.
        ("publiclink.rs", 7),
        // (store.rs was 1: `row["id"]` in list_rows' retain, the id of a row the server's own walk
        // built, never a request body. Card 364 slice 3 made rows a struct, so it reads `row.id` and
        // the text pattern is gone; store/file_list.rs is scanned (the walk covers all of src/) and reads none.)
        // 1: card 547, `row["id"]` of the rows the list of one folder has just built itself, never a body: a
        // row whose new id couldn't be saved is left out of the answer. Nothing is opened by it.
        ("store.rs", 1),
        // 3: card 407 part 2, batch_shown reads the `["id"]` of a failed item in the server's OWN record
        // of a job, after that job was matched to the caller (`who`). It only decides whether a drive's
        // name is hidden from the job's result; nothing is opened or allowed by it.
        // 4: and `row["id"] = …`, the id as the job's answer names it (written, not read).
        ("store/batch.rs", 4),
        ("store/batch_move.rs", 3),
        // 2: card 586, `["files"]` of the server's OWN Bin records. An id a request names is only compared with
        // them, and given a place by `already_back`, which asks sharing::Access.
        ("store/batch_restore.rs", 2),
        // 1: card 694 reads `["files"]` of the server's own Bin record, never a body; it opens nothing, and
        // only decides under which name a locked picture is listed.
        ("store/bin_handover.rs", 1),
        // 1: card 586, `["files"]` of a Bin record: whose rights on that file `deleter_may` then asks.
        ("store/binroles.rs", 1),
        // 1: card 701, the `["id"]` of an answer the SERVER kept for this same person and request, never a
        // request body. It only decides whether that answer is still true (the file is there); if not, the
        // request runs as a new one, with all its checks. Nothing is opened or given out by the id.
        ("store/once.rs", 1),
        ("store/transfer.rs", 2),
    ];
    let pinned: Vec<(String, usize)> = pinned.iter().map(|(f, n)| (f.to_string(), *n)).collect();
    assert_eq!(body_id_reads(), pinned, "a body-id read was added or removed: check its route judges ids through sharing::Access, then pin it");
}

/// Photos routes that take file ids in a JSON body (review 5), each as (uri, body).
const BODY_ROUTES: [(&str, &str); 9] = [
    ("/api/photos/duplicates/keep", r#"{"keep": "ID", "others": []}"#),
    ("/api/photos/duplicates/keep", r#"{"keep": "0000aaaa", "others": ["ID"]}"#),
    ("/api/photos/duplicates/undo", r#"{"keep": "ID", "others": []}"#),
    ("/api/photos/duplicates/preview", r#"{"keep": "ID", "others": []}"#),
    ("/api/photos/duplicates/preview", r#"{"keep": "0000aaaa", "others": ["ID"]}"#),
    ("/api/photos/duplicates/keepmany", r#"{"groups": [{"keep": "ID", "others": []}]}"#),
    ("/api/photos/duplicates/keepmany", r#"{"groups": [{"keep": "0000aaaa", "others": ["ID"]}]}"#),
    ("/api/photos/duplicates/undomany", r#"{"groups": [{"keep": "ID", "etag": "", "binned": []}]}"#),
    // keepall: one id per call. A shared second id ("0000aaaa") was saved by the first call, so the
    // second call counted 1 instead of 2: an order artifact, not a leak (10 Dec, round 6).
    ("/api/photos/duplicates/keepall", r#"{"key": "k1", "ids": ["ID"]}"#),
];

async fn job_end(app: &Shared, ip: &str, cookie: &str, started: &Got) -> String {
    let Some(job) = started.json["job"].as_str() else { return format!("{} {}", started.status, String::from_utf8_lossy(&started.bytes)) };
    let mut status = serde_json::Value::Null;
    for _ in 0..300 {
        status = get(app, ip, &format!("/api/files/batch/{job}"), cookie).await.json;
        if status["state"] != json!("running") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // Times differ run to run: only what the bar shows.
    let keep = ["state", "failed", "results", "ok", "total", "failed_n", "op"].map(|k| (k, status[k].clone()));
    format!("{} {}", started.status, serde_json::Value::from_iter(keep.into_iter().map(|(k, v)| (k.to_string(), v))))
}

#[tokio::test]
async fn every_id_route_answers_for_a_drive_file_as_for_a_made_up_id() {
    let (app, ip, boss, bob, id, fid) = seeded().await;
    // Card 356 S3b: the routes come from the access table (every `{file}` row, by method), not a hand
    // list. The tripwire still counts the gate arms in the source: (files gate arms, Photos routes
    // that hand on `p[2]`, JSON `ids` reads); a changed count means look at the table rows too.
    let bodies: [fn(&str) -> serde_json::Value; 1] = [|i| json!({"op": "bin", "ids": [i]})];
    assert_eq!(
        enumerated(),
        (18, 6, bodies.len()),
        "a file-id route was added or removed: check its row in access_table.tsv, then change these counts"
    );
    let mut routes: Vec<(String, String)> = crate::access_sweep_tests::file_id_routes();
    assert!(routes.len() > 40, "the table gave only {} file-id routes", routes.len());
    // The album-pass variants of two Photos reads (a query on a route the table lists once).
    routes.push(("GET".into(), "/api/photos/info/{}?album=ann/x".into()));
    routes.push(("GET".into(), "/api/photos/faces/{}?album=ann/x".into()));
    let mut batch: Vec<fn(&str) -> serde_json::Value> = bodies.to_vec();
    batch.push(|i| json!({"op": "move", "ids": [i], "folder": "bob"}));
    batch.push(|i| json!({"op": "move", "items": [{"id": i, "folder": "bob"}]}));
    batch.push(|i| json!({"op": "copy", "ids": [i]}));
    batch.push(|i| json!({"op": "rename", "ids": [i], "name": "x.csv"}));
    for (who, cookie) in [("bob", bob.as_str()), ("the server owner", boss.as_str()), ("signed out", "")] {
        for (m, uri) in &routes {
            let fake = made_up(&fid);
            let a = send(&app, &ip, m, &uri.replace("{}", &fid), cookie, &[], b"{}".to_vec()).await;
            let b = send(&app, &ip, m, &uri.replace("{}", &fake), cookie, &[], b"{}".to_vec()).await;
            assert!(!leaks(&a, &id), "{who} sees the drive at {m} {uri}");
            let (ta, tb) = (String::from_utf8_lossy(&a.bytes).replace(&fid, "ID"), String::from_utf8_lossy(&b.bytes).replace(&fake, "ID"));
            assert_eq!((a.status, ta), (b.status, tb), "{who}: {m} {uri} answers unlike a made-up id");
        }
        for body in &batch {
            let fake = made_up(&fid);
            let a = post(&app, &ip, "/api/files/batch", cookie, body(&fid)).await;
            let b = post(&app, &ip, "/api/files/batch", cookie, body(&fake)).await;
            let (ea, eb) = (job_end(&app, &ip, cookie, &a).await, job_end(&app, &ip, cookie, &b).await);
            assert!(!ea.contains(SECRET), "{who} sees the drive in batch {}", body("ID"));
            assert_eq!(
                (a.status, ea.replace(&fid, "ID")),
                (b.status, eb.replace(&fake, "ID")),
                "{who}: batch {} answers unlike a made-up id",
                body("ID")
            );
        }
    }
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let still = get(&app, &ip, &format!("/api/files/{fid}"), &ann).await;
    assert_eq!((still.status, String::from_utf8_lossy(&still.bytes).to_string()), (200, format!("{SECRET},1\n")), "the drive file is untouched");
}

/// Review 7 (root cause): `Store::path_of` turns ANY id into a path, drive files one is not in
/// included, so an id that came from a request must go through `sharing::Access::path_for`. Every
/// raw `.path_of(` outside the test modules is counted per file; the only ones left hold ids the
/// server itself has: imports.rs `workbook` (after `fetch` judged the id), live.rs (the room's
/// own file, joined through `seen_id` and its role check), preview.rs `is_other` (the router's
/// own `p[1]`, already judged by `hide_unseen_ids`), publiclink.rs (the id saved in the link,
/// and a drive file never gets one) and sharing.rs (the resolver itself).
#[test]
fn raw_path_of_only_where_allowed() {
    fn walk(dir: &std::path::Path, top: &std::path::Path, out: &mut Vec<(String, usize)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir).expect("src").flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                walk(&path, top, out);
                continue;
            }
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "tests.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let end = text
                .match_indices("\n#[cfg(test)]\n")
                .find(|(i, m)| {
                    text[i + m.len()..]
                        .lines()
                        .next()
                        .is_some_and(|l| (l.starts_with("mod ") || l.starts_with("pub(crate) mod tests ")) && l.trim_end().ends_with('{'))
                })
                .map_or(text.len(), |(i, _)| i);
            let n = text[..end].matches(".path_of(").count();
            if n > 0 {
                out.push((path.strip_prefix(top).unwrap().to_string_lossy().replace('\\', "/"), n));
            }
        }
    }
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    walk(&top, &top, &mut found);
    found.sort();
    // live.rs (card 303 8a): `live_role` resolves the file's place now itself, before the access
    // view, and judges a drive file by the member role there (no access for a non-member). A
    // recheck finds the place once per room (`recheck_place`, no `.path_of`) and passes it in.
    // 8 since card 640: the two looks of `save_file` are one closure, `find`, for the room's own file; one of them is
    // the room's look for its own file (live_away.rs), and one its reading of that file (live_disk.rs, card 682).
    // publiclink.rs 1 (card 355 S3a, was 2): `live_path` alone, with the id saved in the link entry the
    // token found; nothing in the request names it (publicview_a_token_reaches_only_its_own_file).
    // store/once.rs 1 (card 701): is the file of the server's own kept answer still there, yes or no; the id is
    // not from the request, and the place found goes nowhere.
    let allowed: Vec<(String, usize)> = [
        ("imports.rs", 1),
        ("live.rs", 6),
        ("live_away.rs", 1),
        ("live_disk.rs", 1),
        ("preview.rs", 1),
        ("publiclink.rs", 1),
        ("sharing.rs", 1),
        ("store/once.rs", 1),
    ]
    .iter()
    .map(|(f, n)| (f.to_string(), *n))
    .collect();
    assert_eq!(found, allowed, "a raw store.path_of call was added or removed: use Access::path_for for ids from a request");
}

/// Review 7: ids that come in a body or in formula text (imports `source`, a live IMPORTRANGE),
/// album items and zip folder guesses answer for a drive file one is not in as for a made-up id.
#[tokio::test]
async fn ids_from_bodies_and_formulas_answer_as_made_up_ids() {
    let (app, ip, boss, bob, id, fid) = seeded().await;
    let fake = made_up(&fid);
    let users = auth::users(&app.store);
    let user = |n: &str| users.iter().find(|u| u.username == n).cloned().unwrap();
    for (who, cookie, name) in [("the server owner", boss.as_str(), "boss"), ("bob", bob.as_str(), "bob")] {
        // H1: each one's own sheet allowing the drive file as an import source.
        let up = send(&app, &ip, "POST", &format!("/api/files?name={name}dest.csv&as_is=1"), cookie, &[], b"1\n".to_vec()).await;
        assert_eq!(up.status, 201, "{who} uploads: {}", up.json);
        let dest = up.json["id"].as_str().unwrap().to_string();
        let imports_url = format!("/api/files/{dest}/imports");
        let allow = |src: String| post(&app, &ip, &imports_url, cookie, json!({"source": src}));
        let (a, b) = (allow(fid.clone()).await, allow(fake.clone()).await);
        assert!(!leaks(&a, &id), "{who} sees the drive at imports source");
        let (ta, tb) = (String::from_utf8_lossy(&a.bytes).replace(&fid, "ID"), String::from_utf8_lossy(&b.bytes).replace(&fake, "ID"));
        assert_eq!((a.status, ta), (b.status, tb), "{who}: imports source answers unlike a made-up id");
        // H1: a live IMPORTRANGE of the drive id (an allow saved before this fix, as for a made-up id).
        for src in [&fid, &fake] {
            crate::imports::set_allowed(&app.imports, &app.store, &dest, src, name).unwrap();
        }
        let live = |src: &str| crate::imports::fetch_allowed(&app, &dest, src, "A1:B2").map_err(|e| e.name().to_string()).map(|j| j.to_string());
        let (la, lb) = (live(&fid), live(&fake));
        assert!(!format!("{la:?}").contains(SECRET), "{who}: IMPORTRANGE carries the drive file's cells");
        assert_eq!(la, lb, "{who}: a live IMPORTRANGE of a drive file answers unlike a made-up id");
        let u = user(name);
        let direct = |src: &str| crate::imports::fetch(&app, &dest, Some(&u), src, "A1:B2").map_err(|e| e.name().to_string()).map(|j| j.to_string());
        assert_eq!(direct(&fid), direct(&fake), "{who}: IMPORTRANGE fetch answers unlike a made-up id");
        // Low: a zip of the drive's folder as a guess.
        let fake_drive = made_up(&id);
        let zip = |d: &str| post(&app, &ip, "/api/zip", cookie, json!({"folders": [format!("+{d}")]}));
        let (za, zb) = (zip(&id).await, zip(&fake_drive).await);
        assert_eq!((za.status, &za.bytes), (zb.status, &zb.bytes), "{who}: zip folder guess answers unlike a missing drive");
    }
    // M1: a drive picture never goes into an album, not even its own member's.
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let up = send(&app, &ip, "POST", &format!("/api/files?name={SECRET}.jpg&as_is=1&folder=%2B{id}"), &ann, &[], b"\xff\xd8\xff\xd9".to_vec()).await;
    assert_eq!(up.status, 201, "ann uploads a picture into her drive: {}", up.json);
    let pic = up.json["id"].as_str().unwrap().to_string();
    let made = post(&app, &ip, "/api/photos/albums", &ann, json!({"name": "Mine", "files": [pic]})).await;
    assert_eq!(made.json["count"], json!(0), "a drive picture made it into a new album: {}", made.json);
    let al = made.json["id"].as_str().unwrap_or_default().to_string();
    let add = post(&app, &ip, &format!("/api/photos/albums/{al}/add"), &ann, json!({"files": [pic]})).await;
    assert!(!String::from_utf8_lossy(&add.bytes).contains(&pic), "a drive picture was added to a personal album: {}", add.json);
    let shared = post(&app, &ip, &format!("/api/photos/albums/ann/{al}/add"), &ann, json!({"files": [pic]})).await;
    assert!(!String::from_utf8_lossy(&shared.bytes).contains(&pic), "a drive picture was added to a shared album: {}", shared.json);
    let mut all = crate::photos::albums::load_for(&app, "ann");
    assert!(all.iter().all(|a| !a.to_string().contains(&pic)), "an album holds the drive picture");
    // An album row saved before (as an old server could) shows only to the drive's members.
    all[0]["files"] = json!([pic]);
    all[0]["members"] = json!([["bob", "viewer"]]);
    assert!(crate::photos::albums::save_for(&app, "ann", all).is_ok());
    let seen = get(&app, &ip, &format!("/api/photos/albums/ann/{al}"), &bob).await;
    assert!(!leaks(&seen, &id) && !String::from_utf8_lossy(&seen.bytes).contains(&pic), "bob sees the drive picture in an album: {}", seen.json);
}

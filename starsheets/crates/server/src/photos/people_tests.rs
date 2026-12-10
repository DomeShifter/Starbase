//! People through the router: names are per account, never shown to anyone else.

use super::http::{Got, get, send};
use super::*;
use crate::photos::faces::{self, Found};
use crate::{Shared, auth};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn face(e: [f32; 4]) -> Found {
    Found { x: 0.1, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() }
}

#[tokio::test]
async fn a_name_is_seen_only_by_the_account_that_gave_it() {
    let root = tmp("people");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    // Ada and Bob each have their own copies of the same two pictures (same content, same faces).
    for p in ["ada/Pics/a.jpg", "bob/Mine/a.jpg", "ada/Pics/b.jpg", "bob/Mine/b.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        let img = if p.ends_with("a.jpg") { halves(60, 40) } else { halves(40, 60) };
        std::fs::write(s.full(p), jpeg(&img)).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    for (u, f) in [("ada", "ada/Pics"), ("bob", "bob/Mine")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await.status, 200);
    }
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < 4 {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // One person's face in both pictures (as the face worker would keep them), then grouped.
    let model = ph.face_model().to_string();
    let thumbs: std::collections::BTreeSet<String> = ph.with_db(faces::thumb_paths).unwrap().into_iter().map(|(t, _)| t).collect();
    assert_eq!(thumbs.len(), 2, "same content, same thumbnail key");
    for (i, t) in thumbs.iter().enumerate() {
        ph.with_db(|ix| faces::keep(ix, t, &model, &[face([1.0, 0.02 * i as f32, 0.0, 0.0])])).unwrap();
    }
    faces::regroup(ph.db_lock(), &model).unwrap();

    let ada = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let g = ada["groups"][0]["id"].as_str().expect("one group").to_string();
    // The cover face as its own sharp picture (cut from the 1024 thumbnail), only for who may see it.
    let cover = &ada["groups"][0]["cover"];
    let url = format!("/api/photos/people/face/{}/{}", cover["face"], cover["id"].as_str().unwrap());
    let pic = get(&app, &url, Some("ada"), &[]).await;
    assert_eq!(pic.status, 200, "{url}");
    assert_eq!(image::load_from_memory(&pic.bytes).unwrap().width(), 256);
    assert_eq!(get(&app, &url, Some("bob"), &[]).await.status, 403, "not Bob's picture");
    assert_eq!(get(&app, &format!("/api/photos/people/face/999999/{}", cover["id"].as_str().unwrap()), Some("ada"), &[]).await.status, 404);
    let named = post(&app, &format!("/api/photos/people/{g}/name"), "ada", json!({"name": "Sally Ride"})).await;
    assert_eq!(named.status, 200);
    let p = named.json["id"].as_str().unwrap().to_string();
    let ada = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!(ada["people"][0]["name"], "Sally Ride");

    // Bob sees the faces in his own pictures, but never Ada's name for them.
    let bob = get(&app, "/api/photos/people", Some("bob"), &[]).await.json;
    assert!(!bob.to_string().contains("Sally Ride"), "{bob}");
    assert_eq!(bob["people"], json!([]));
    assert_eq!(bob["groups"][0]["id"], p.as_str());
    assert_eq!(bob["groups"][0]["name"], "");
    let one = get(&app, &format!("/api/photos/people/{p}"), Some("bob"), &[]).await.json;
    assert_eq!(one["name"], "");
    assert!(!one.to_string().contains("Sally Ride"));

    let bob_pic = one["photos"][0]["id"].as_str().unwrap().to_string();
    let unnamed = get(&app, &format!("/api/photos/faces/{bob_pic}"), Some("bob"), &[]).await.json;
    assert_eq!((unnamed["people"].clone(), unnamed["unnamed"].clone()), (json!([]), json!(1)), "{unnamed}");
    // Bob's own name is his alone.
    assert_eq!(post(&app, &format!("/api/photos/people/{p}/name"), "bob", json!({"name": "Mae"})).await.status, 200);
    assert_eq!(get(&app, "/api/photos/people", Some("bob"), &[]).await.json["people"][0]["name"], "Mae");
    assert_eq!(get(&app, "/api/photos/people", Some("ada"), &[]).await.json["people"][0]["name"], "Sally Ride");

    // The viewer's Info panel: the faces in one picture, with the asker's own names only.
    let ada_pic = get(&app, &format!("/api/photos/people/{p}"), Some("ada"), &[]).await.json["photos"][0]["id"].as_str().unwrap().to_string();
    let mine = get(&app, &format!("/api/photos/faces/{ada_pic}"), Some("ada"), &[]).await;
    assert_eq!(mine.status, 200);
    assert_eq!(mine.json["people"][0]["name"], "Sally Ride", "{}", mine.json);
    assert_eq!(mine.json["people"][0]["id"], p.as_str());
    assert_eq!(mine.json["people"][0]["pic"], ada_pic.as_str());
    assert_eq!(mine.json["unnamed"], 0);
    let his = get(&app, &format!("/api/photos/faces/{bob_pic}"), Some("bob"), &[]).await.json;
    assert_eq!(his["people"][0]["name"], "Mae");
    assert!(!his.to_string().contains("Sally Ride"), "{his}");
    // Someone else's picture, or none: not found (nothing about its faces).
    for (pic, who) in [(&ada_pic, "bob"), (&bob_pic, "ada")] {
        let r = get(&app, &format!("/api/photos/faces/{pic}"), Some(who), &[]).await;
        assert_eq!(r.status, 404, "{who} asking for {pic}");
        assert!(!r.json.to_string().contains("Mae") && !r.json.to_string().contains("Sally"));
    }
    assert_eq!(get(&app, "/api/photos/faces/nope", Some("ada"), &[]).await.status, 404);

    assert_eq!(get(&app, &format!("/api/photos/faces/{ada_pic}"), None, &[]).await.status, 401);
    // Ignore (a stranger), then every way back. Nothing is ever deleted.
    let list = |who: &'static str| {
        let app = app.clone();
        async move { get(&app, "/api/photos/people", Some(who), &[]).await.json }
    };
    assert_eq!(post(&app, &format!("/api/photos/people/{p}/ignore"), "ada", json!({})).await.status, 200);
    let v = list("ada").await;
    assert_eq!((v["people"].clone(), v["groups"].clone(), v["ignored_count"].clone()), (json!([]), json!([]), json!(2)), "{v}");
    let ig: Vec<i64> = v["ignored"].as_array().unwrap().iter().map(|f| f["face"].as_i64().unwrap()).collect();
    assert_eq!(post(&app, "/api/photos/people/marked/isface", "ada", json!({"faces": [ig[0]]})).await.status, 404, "not on that list");
    assert_eq!(post(&app, "/api/photos/people/marked/unignore", "ada", json!({"faces": [999_999]})).await.status, 404);
    assert_eq!(post(&app, "/api/photos/people/marked/unignore", "ada", json!({"faces": ig})).await.status, 200);
    let v = list("ada").await;
    assert_eq!((v["ignored_count"].clone(), v["groups"].as_array().unwrap().len()), (json!(0), 1), "back as one unnamed group: {v}");
    // Not a face, from a group; then "It is a face"; then assign one to a person.
    let g = v["groups"][0]["id"].as_str().unwrap().to_string();
    let one = get(&app, &format!("/api/photos/people/{g}"), Some("ada"), &[]).await.json;
    let f0 = one["faces"][0]["face"].as_i64().unwrap();
    assert_eq!(post(&app, &format!("/api/photos/people/{g}/notface"), "ada", json!({"faces": [f0]})).await.status, 200);
    let v = list("ada").await;
    assert_eq!(v["notfaces"][0]["face"], f0);
    assert_eq!(post(&app, "/api/photos/people/marked/isface", "ada", json!({"faces": [f0]})).await.status, 200);
    assert_eq!(list("ada").await["notfaces_count"], 0);
    assert_eq!(post(&app, &format!("/api/photos/people/{g}/ignore"), "ada", json!({"faces": [f0]})).await.status, 200);
    let named = post(&app, &format!("/api/photos/people/{g}/name"), "ada", json!({"name": "Kim"})).await.json["id"].as_str().unwrap().to_string();
    assert_eq!(post(&app, "/api/photos/people/marked/assign", "ada", json!({"faces": [f0], "into": named})).await.status, 200);
    let v = list("ada").await;
    assert_eq!((v["ignored_count"].clone(), v["people"][0]["count"].clone()), (json!(0), json!(2)), "{v}");
    // The group page path (verify of #183): ignore one face of a two-face group, then "Not a face"
    // for the faces still on the page, by id (the group itself may be gone after the regroup).
    let v = list("ada").await;
    let pid = v["people"][0]["id"].as_str().unwrap().to_string();
    let page = get(&app, &format!("/api/photos/people/{pid}"), Some("ada"), &[]).await.json;
    let ids: Vec<i64> = page["faces"].as_array().unwrap().iter().map(|f| f["face"].as_i64().unwrap()).collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(post(&app, "/api/photos/people/faces/ignore", "ada", json!({"faces": [ids[0]]})).await.status, 200);
    faces::regroup(ph.db_lock(), &model).unwrap();
    assert_eq!(post(&app, "/api/photos/people/faces/notface", "ada", json!({"faces": [ids[1]]})).await.status, 200);
    // Sent again (a lost reply): safe, nothing more changes (card 240 review). Marked otherwise: refused.
    let again = post(&app, "/api/photos/people/faces/notface", "ada", json!({"faces": [ids[1]]})).await;
    assert_eq!((again.status, again.json["changed"].clone()), (200, json!(0)), "already marked");
    assert_eq!(post(&app, "/api/photos/people/faces/notface", "ada", json!({"faces": [ids[0]]})).await.status, 404, "ignored, not 'not a face'");
    let v = list("ada").await;
    assert_eq!((v["ignored_count"].clone(), v["notfaces_count"].clone()), (json!(1), json!(1)), "{v}");
    assert!(v["ignored"][0]["grp"].as_i64().is_some(), "marked faces say their group: {v}");

    // Explicit libraries isolate metadata for byte-identical copies while keeping cached bytes.
    for (name, folder) in [("ada", "Pics"), ("bob", "Mine")] {
        let account = auth::users(&app.store).into_iter().find(|u| u.username == name).unwrap();
        crate::mounts::set_roots(&app.store, &account, None, Some(crate::mounts::PhotosChoice::Folder(folder.into()))).unwrap();
        // Choosing a library no longer changes an account's scope (its faces would be orphaned); give each its own, as accounts that chose one before lists existed have.
        let mut prefs = crate::spaces::prefs_for_display(&app.store, name);
        prefs.get_mut("library_paths").unwrap()["face_scope"] = json!(format!("scope-{name}"));
        crate::spaces::replace_prefs(&app.store, name, &prefs).unwrap();
        let scoped = crate::mounts::face_model(&app.store, Some(&account), &model);
        assert_ne!(scoped, model);
        let active = std::collections::HashMap::from([(scoped.clone(), thumbs.iter().cloned().collect())]);
        let (recheck, jobs) = ph.with_db(|ix| faces::scoped_jobs(ix, &active, 16)).unwrap();
        assert!(!recheck);
        assert_eq!(jobs.len(), 2);
        assert!(jobs.iter().all(|(_, partition)| partition == &scoped));
        assert!(get(&app, "/api/photos/people", Some(name), &[]).await.json["groups"].as_array().unwrap().is_empty());
        for t in &thumbs {
            ph.with_db(|ix| faces::keep(ix, t, &scoped, &[face([1.0, 0.0, 0.0, 0.0])])).unwrap();
        }
        faces::regroup(ph.db_lock(), &scoped).unwrap();
    }
    let ada = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let bob = get(&app, "/api/photos/people", Some("bob"), &[]).await.json;
    assert_ne!(ada["groups"][0]["id"], bob["groups"][0]["id"]);
    let ada_group = ada["groups"][0]["id"].as_str().unwrap();
    let ada_face = &ada["groups"][0]["cover"]["face"];
    let bob_files = get(&app, &format!("/api/photos/people/{}", bob["groups"][0]["id"].as_str().unwrap()), Some("bob"), &[]).await.json;
    for photo in bob_files["photos"].as_array().unwrap() {
        let id = photo["id"].as_str().unwrap();
        let url = format!("/api/photos/people/face/{ada_face}/{id}");
        assert_eq!(get(&app, &url, Some("bob"), &[]).await.status, 404);
    }
    assert_eq!(post(&app, &format!("/api/photos/people/{ada_group}/name"), "ada", json!({"name": "Private Ada"})).await.status, 200);
    assert!(!get(&app, "/api/photos/people", Some("bob"), &[]).await.json.to_string().contains("Private Ada"));
    let _ = std::fs::remove_dir_all(root);
}

/// A server with Ada's one picture whose faces `embs` are kept as the face worker would, and
/// regrouped when `group` (automatic grouping leaves singletons without a group).
pub(super) async fn one_picture(name: &str, embs: &[[f32; 4]], group: bool) -> (Shared, std::path::PathBuf, String) {
    let root = tmp(name);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ada", "Ada", "adapassword").unwrap();
    auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    std::fs::create_dir_all(s.full("ada/Pics/x.jpg").parent().unwrap()).unwrap();
    std::fs::write(s.full("ada/Pics/x.jpg"), jpeg(&halves(60, 40))).unwrap();
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada/Pics", Some("ada"), &[], "").await.status, 200);
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().is_empty() {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let model = ph.face_model().to_string();
    let thumb = ph.with_db(faces::thumb_paths).unwrap()[0].0.clone();
    let found: Vec<Found> = embs.iter().map(|e| face(*e)).collect();
    ph.with_db(|ix| faces::keep(ix, &thumb, &model, &found)).unwrap();
    if group {
        faces::regroup(ph.db_lock(), &model).unwrap();
    }
    (app, root, model)
}

#[tokio::test]
async fn a_face_with_no_group_gets_its_own_entry_to_open_name_or_assign() {
    // Two faces nothing like each other: both stay loose (no person, no group), already detected.
    let (app, root, _) = one_picture("people-loose", &[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]], true).await;
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let ids: Vec<String> = l["groups"].as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids.len(), 2, "{l}");
    assert!(ids.iter().all(|i| i.starts_with('f')), "single-face entries are keyed by the face id: {ids:?}");
    assert_eq!(l["groups_total"], 2);
    let (a, b) = (&ids[0], &ids[1]);
    // It opens, with its one face, only for who may see the picture.
    let one = get(&app, &format!("/api/photos/people/{a}"), Some("ada"), &[]).await;
    assert_eq!((one.status, one.json["faces"].as_array().unwrap().len()), (200, 1), "{}", one.json);
    assert_eq!(get(&app, &format!("/api/photos/people/{a}"), Some("bob"), &[]).await.status, 404);
    // Named: it becomes a person.
    let named = post(&app, &format!("/api/photos/people/{a}/name"), "ada", json!({"name": "Sally"})).await;
    assert_eq!(named.status, 200, "{}", named.json);
    let p = named.json["id"].as_str().unwrap().to_string();
    assert!(p.starts_with('p'));
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!((l["people"][0]["name"].clone(), l["groups"].as_array().unwrap().len()), (json!("Sally"), 1), "{l}");
    // The other one is given to her (a merge into an existing person).
    let m = post(&app, &format!("/api/photos/people/{b}/merge"), "ada", json!({"into": p})).await;
    assert_eq!(m.status, 200, "{}", m.json);
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!((l["groups"].clone(), l["groups_total"].clone()), (json!([]), json!(0)), "{l}");
    let she = get(&app, &format!("/api/photos/people/{p}"), Some("ada"), &[]).await.json;
    assert_eq!(she["faces"].as_array().unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_new_face_shows_at_once_and_ignored_ones_stay_out() {
    // Kept by the worker, never regrouped (no rescan, no grouping pass): still offered.
    let (app, root, model) = one_picture("people-new", &[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]], false).await;
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!(l["groups"].as_array().unwrap().len(), 3, "{l}");
    // An ignored face and a "not a face" stay out, as before.
    let ph = service(&app.store).unwrap();
    let all = ph.with_db(|ix| faces::faces(ix, &model)).unwrap();
    ph.with_db(|ix| faces::mark(ix, &[all[0].id], faces::IGNORED)).unwrap();
    ph.with_db(|ix| faces::mark(ix, &[all[1].id], faces::NOT_FACE)).unwrap();
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!(l["groups"].as_array().unwrap().len(), 1, "{l}");
    assert_eq!(l["groups"][0]["id"], format!("f{}", all[2].id).as_str());
    assert_eq!((l["ignored_count"].clone(), l["notfaces_count"].clone()), (json!(1), json!(1)));
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn more_than_300_unnamed_entries_are_all_reachable() {
    let embs: Vec<[f32; 4]> = (0..320).map(|i| [1.0, i as f32, 0.0, 0.0]).collect();
    let (app, root, _) = one_picture("people-many", &embs, false).await;
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!((l["groups"].as_array().unwrap().len(), l["groups_total"].clone()), (300, json!(320)), "first page, with the total");
    let all = get(&app, "/api/photos/people?groups=1000", Some("ada"), &[]).await.json;
    let ids: std::collections::BTreeSet<&str> = all["groups"].as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 320, "no entry hidden by the page size");
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_same_person_question_says_how_many_pictures_its_group_is_in() {
    // Two faces nothing alike: one named Sally, the other made a borderline match for her.
    let (app, root, _) = one_picture("people-question-count", &[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]], true).await;
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let ids: Vec<String> = l["groups"].as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap().to_string()).collect();
    let named = post(&app, &format!("/api/photos/people/{}/name", ids[0]), "ada", json!({"name": "Sally"})).await;
    let p: i64 = named.json["id"].as_str().unwrap()[1..].parse().unwrap();
    let other: i64 = ids[1][1..].parse().unwrap();
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE faces SET suggest = ?1 WHERE id = ?2", [p, other])).unwrap();
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let q = &l["questions"][0];
    assert_eq!((q["face"].clone(), q["name"].clone(), q["count"].clone()), (json!(other), json!("Sally"), json!(1)), "{l}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn same_person_questions_come_biggest_group_first_then_closest_then_lowest_id() {
    use super::people::{Cand, order_questions};
    let c = |count, sim, face| Cand { count, sim, face, q: json!({"face": face}) };
    let mut qs = vec![c(1, 0.9, 1), c(50, 0.2, 2), c(10, 0.5, 3), c(10, 0.7, 5), c(10, 0.7, 4)];
    order_questions(&mut qs);
    assert_eq!(qs.iter().map(|q| q.face).collect::<Vec<_>>(), [2, 4, 5, 3, 1], "50 first, equal sizes by closeness then id, the 1-face last");
}

#[tokio::test]
async fn all_the_same_person_questions_are_reachable_past_the_first_20() {
    // 25 faces nothing alike; one named, the other 24 suggested to it: 24 questions.
    let embs: Vec<[f32; 4]> = (0..25).map(|i| [1.0, i as f32, 0.0, 0.0]).collect();
    let (app, root, _) = one_picture("people-q-many", &embs, false).await;
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    let ids: Vec<String> = l["groups"].as_array().unwrap().iter().map(|g| g["id"].as_str().unwrap().to_string()).collect();
    let named = post(&app, &format!("/api/photos/people/{}/name", ids[0]), "ada", json!({"name": "Sally"})).await;
    let p: i64 = named.json["id"].as_str().unwrap()[1..].parse().unwrap();
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE faces SET suggest = ?1 WHERE person IS NULL", [p])).unwrap();
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!((l["questions"].as_array().unwrap().len(), l["questions_total"].clone()), (20, json!(24)), "first page, with the total");
    let all = get(&app, "/api/photos/people?questions=1000", Some("ada"), &[]).await.json;
    assert_eq!(all["questions"].as_array().unwrap().len(), 24, "see all reaches every one");
    assert!(all["questions"][0]["more"].is_array(), "the card carries the group's other faces");
    let _ = std::fs::remove_dir_all(root);
}

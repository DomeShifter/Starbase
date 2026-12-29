//! Card 585 (card 303's plan): no faces are learned from a shared drive's pictures, in both ways
//! the worker picks its work; the names of people in one's own pictures don't change.

use std::collections::BTreeSet;

use super::faces::Found;
use super::http::{get, send};
use super::*;
use crate::{Shared, auth};
use serde_json::json;

/// bob is Manager of a drive; with `picks` he looks for pictures only in bob/Pics.
pub(super) async fn world(name: &str, picks: bool, files: &[(&str, u32)]) -> (Shared, String) {
    let s = Store { root: tmp(&format!("drive-faces-{name}")), keep: 3, spaces: true };
    for u in ["ada", "bob"] {
        auth::add(&s, u, u, &format!("{u}password1")).unwrap();
    }
    std::fs::create_dir_all(s.full("bob/Pics")).unwrap();
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let ask = async |uri: &str, body: Value| {
        let r = send(&app, "POST", uri, Some("bob"), &[], &body.to_string()).await;
        assert_eq!(r.status, 200, "{uri}: {}", r.json);
        r.json
    };
    let id = ask("/api/drives", json!({"name": "Team"})).await["id"].as_str().unwrap().to_string();
    if picks {
        ask("/api/library-paths/photos-mode", json!({"mode": "only"})).await;
        ask("/api/library-paths/photos-only", json!({"path": "bob/Pics"})).await;
    }
    for (path, n) in files {
        let full = app.store.full(&path.replace("DRIVE", &format!("+{id}")));
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, jpeg(&halves(20 + n, 30))).unwrap();
    }
    {
        // The server may be writing the same list now: every caller holds the store lock.
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        app.store.synced_index().unwrap();
    }
    crate::listcache::changed();
    ask("/api/photos/enable?folder=bob/Pics", json!({})).await;
    let g = get(&app, &format!("/api/photos?folder=%2B{id}&sub=1"), Some("bob"), &[]).await;
    assert_eq!((g.status, &g.json["enabled"]), (200, &json!(true)), "{}", g.json);
    testkit::settle_async(&service(&app.store).unwrap()).await;
    (app, id)
}

fn thumb(ph: &Photos, path: &str) -> String {
    ph.with_db(faces::thumb_paths).unwrap().into_iter().find(|(_, p)| p == path).unwrap_or_else(|| panic!("{path} was not read")).0
}

fn jobs(ph: &Photos) -> (bool, BTreeSet<String>) {
    let model = ph.face_model().to_string();
    let (recheck, jobs) = ph.face_jobs(ph.active_face_libraries(&model).as_ref(), &model, &mut Default::default());
    (recheck, jobs.into_iter().map(|(t, _)| t).collect())
}

/// New work and the re-check, for accounts that chose Photos folders and for a server where
/// nobody did: a picture only in the drive is left alone, a copy of an own one is not.
#[tokio::test]
async fn the_worker_never_picks_a_drives_picture() {
    for picks in [true, false] {
        let files = [("bob/Pics/own.jpg", 1), ("DRIVE/own copy.jpg", 1), ("DRIVE/a/theirs.jpg", 2)];
        let (app, id) = world(&format!("pick-{picks}"), picks, &files).await;
        let ph = service(&app.store).unwrap();
        let model = ph.face_model().to_string();
        assert_eq!(ph.active_face_libraries(&model).is_some(), picks, "control: which of the two ways");
        let (own, theirs) = (thumb(&ph, "bob/Pics/own.jpg"), thumb(&ph, &format!("+{id}/a/theirs.jpg")));
        assert_eq!(own, thumb(&ph, &format!("+{id}/own copy.jpg")), "control: one content, two places");
        assert_eq!(jobs(&ph), (false, BTreeSet::from([own.clone()])), "picks {picks}: new work");
        assert_eq!(ph.face_progress(&model), (0, 1, 0), "picks {picks}: the drive's picture is not work left over");
        // Both looked at by an older finder (theirs before it was moved into the drive).
        for t in [&own, &theirs] {
            ph.with_db(|ix| faces::keep(ix, t, &model, &[])).unwrap();
        }
        assert_eq!(jobs(&ph), (true, BTreeSet::new()), "control: nothing left");
        ph.db().conn().execute("UPDATE faces_done SET detect = 0", []).unwrap();
        assert_eq!(jobs(&ph), (true, BTreeSet::from([own])), "picks {picks}: the re-check");
    }
}

/// More drive pictures than are picked at once, all newer: the own one still gets its turn.
#[tokio::test]
async fn many_drive_pictures_hide_no_own_one() {
    let names: Vec<String> = (2..22).map(|n| format!("DRIVE/{n}.jpg")).collect();
    let mut files: Vec<(&str, u32)> = names.iter().zip(2..).map(|(p, n)| (p.as_str(), n)).collect();
    files.push(("bob/Pics/own.jpg", 1));
    let (app, _) = world("many", false, &files).await;
    let ph = service(&app.store).unwrap();
    ph.db().conn().execute_batch("UPDATE photos SET taken = CASE WHEN path LIKE '+%' THEN '2026-01-01' ELSE '2001-01-01' END").unwrap();
    assert_eq!(ph.with_db(|ix| faces::todo(ix, ph.face_model(), 16)).unwrap().len(), 16, "control: the drive fills a whole round");
    assert_eq!(jobs(&ph), (false, BTreeSet::from([thumb(&ph, "bob/Pics/own.jpg")])));
}

/// The one picture in which Kim was confirmed is moved into a drive; her other picture, named by
/// itself, keeps her name after a regroup.
#[tokio::test]
async fn a_confirmed_picture_moved_into_a_drive_still_names_the_others() {
    let (app, id) = world("move", true, &[("bob/Pics/confirmed.jpg", 1), ("bob/Pics/other.jpg", 2)]).await;
    let ph = service(&app.store).unwrap();
    let model = ph.active_face_libraries(ph.face_model()).unwrap().into_keys().next().unwrap();
    let face = || Found { x: 0.1, y: 0.1, w: 0.4, h: 0.4, score: 0.95, px: 80.0, emb: vec![1.0, 0.0, 0.0, 0.0] };
    let regroup = || {
        for (model, thumbs) in &ph.active_face_libraries(ph.face_model()).unwrap() {
            faces::regroup_in(ph.db_lock(), model, Some(thumbs)).unwrap();
        }
    };
    let people = async || get(&app, "/api/photos/people", Some("bob"), &[]).await.json;
    let confirmed = thumb(&ph, "bob/Pics/confirmed.jpg");
    ph.with_db(|ix| faces::keep(ix, &confirmed, &model, &[face()])).unwrap();
    regroup();
    let one = people().await["groups"][0]["id"].as_str().expect("the face, not named yet").to_string();
    let r = send(&app, "POST", &format!("/api/photos/people/{one}/name"), Some("bob"), &[], r#"{"name": "Kim"}"#).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let other = thumb(&ph, "bob/Pics/other.jpg");
    ph.with_db(|ix| faces::keep(ix, &other, &model, &[face()])).unwrap();
    regroup();
    let person = || ph.with_db(|ix| faces::faces(ix, &model)).unwrap().into_iter().find(|f| f.thumb == other).unwrap().person;
    let kim = person();
    assert!(kim.is_some(), "control: named by itself: {}", people().await);

    let file = app.store.index().iter().find(|(_, p)| *p == "bob/Pics/confirmed.jpg").unwrap().0.clone();
    let r = send(&app, "POST", &format!("/api/files/{file}/move?folder=%2B{id}"), Some("bob"), &[], "").await;
    assert_eq!(r.status, 200, "{}", r.json);
    testkit::settle_async(&ph).await;
    let _ = thumb(&ph, &format!("+{id}/confirmed.jpg"));
    regroup();
    assert_eq!(person(), kim, "the other picture lost her name");
    let p = people().await;
    assert_eq!((&p["people"][0]["name"], &p["people"][0]["count"]), (&json!("Kim"), &json!(1)), "only her own picture counts: {p}");
}

/// Card 590: "Delete all face data" covers one's own picture that also lies in a shared drive (no
/// faces are kept for a drive); a picture another account has in its own folder keeps them for
/// that account, and one only in the drive is not one's own. AI tags, which a drive's pictures
/// do have, stay on the drive's copy.
#[tokio::test]
async fn deleting_face_data_covers_an_own_picture_that_also_lies_in_a_drive() {
    let files = [("bob/Pics/own.jpg", 1), ("DRIVE/own copy.jpg", 1), ("DRIVE/theirs.jpg", 2), ("bob/Pics/both.jpg", 3), ("ada/Pics/both.jpg", 3)];
    let (app, id) = world("forget", false, &files).await;
    let ph = service(&app.store).unwrap();
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ada/Pics", Some("ada"), &[], "").await.status, 200);
    testkit::settle_async(&ph).await;
    let (own, theirs, both) = (thumb(&ph, "bob/Pics/own.jpg"), thumb(&ph, &format!("+{id}/theirs.jpg")), thumb(&ph, "ada/Pics/both.jpg"));
    assert_eq!((&own, &both), (&thumb(&ph, &format!("+{id}/own copy.jpg")), &thumb(&ph, "bob/Pics/both.jpg")), "control: one content, two places");
    let (model, tmodel) = (ph.face_model().to_string(), ph.tags_model());
    let emb: Vec<f32> = (0..tags::FINGERPRINT_LEN).map(|i| i as f32 / 1000.0).collect();
    for t in [&own, &theirs, &both] {
        let face = Found { x: 0.1, y: 0.1, w: 0.4, h: 0.4, score: 0.95, px: 80.0, emb: vec![1.0, 0.0, 0.0, 0.0] };
        ph.with_db(|ix| faces::keep(ix, t, &model, &[face])).unwrap();
        ph.with_db(|ix| tags::keep(ix, t, tmodel, &emb, &[("dog".to_string(), 0.3)])).unwrap();
    }
    let count = |table: &str, t: &str| -> i64 {
        ph.with_db(|ix| ix.conn().query_row(&format!("SELECT COUNT(*) FROM {table} WHERE thumb = ?1"), [t], |r| r.get(0))).unwrap()
    };
    let r = send(&app, "POST", "/api/photos/faces/delete", Some("bob"), &[], "{}").await;
    assert_eq!((r.status, count("faces", &own)), (200, 0), "{}", r.json);
    assert_eq!((count("faces", &theirs), count("faces", &both)), (1, 1));
    assert_eq!(count("faces_done", &own), 1, "not looked at again");
    let r = send(&app, "POST", "/api/photos/tags/delete", Some("bob"), &[], "{}").await;
    assert_eq!((r.status, count("ai_tags", &own), count("ai_tags", &theirs)), (200, 1, 1), "{}", r.json);
}

/// Moved by hand (outside Starbase) into a drive and back, a picture is read again as a new one. Its
/// faces keep their person, their name and "not this person": those go by the picture's content.
#[tokio::test]
async fn a_move_by_hand_into_a_drive_and_back_keeps_the_names() {
    let (app, id) = world("by-hand", true, &[("bob/Pics/a.jpg", 1)]).await;
    let ph = service(&app.store).unwrap();
    let key = thumb(&ph, "bob/Pics/a.jpg");
    let face = |x: f32, e: [f32; 4]| Found { x, y: 0.1, w: 0.2, h: 0.4, score: 0.95, px: 80.0, emb: e.to_vec() };
    let two = [face(0.1, [1.0, 0.0, 0.0, 0.0]), face(0.6, [0.0, 1.0, 0.0, 0.0])];
    ph.with_db(|ix| faces::keep(ix, &key, ph.face_model(), &two)).unwrap();
    ph.with_db(|ix| {
        let ids: Vec<i64> = ix.conn().prepare("SELECT id FROM faces ORDER BY id")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let kim = faces::name(ix, faces::Who::Loose(ids[0]), "bob", "Kim")?;
        ix.conn().execute("INSERT INTO face_not(face, person) VALUES(?1, ?2)", [ids[1], kim])
    })
    .unwrap();
    // (face, person, name, not this person) of each.
    type Told = (i64, Option<i64>, Option<String>, Option<i64>);
    let state = || -> Vec<Told> {
        ph.with_db(|ix| {
            let sql = "SELECT f.id, f.person, n.name, x.person FROM faces f LEFT JOIN person_names n ON n.person = f.person AND n.user = 'bob'
                       LEFT JOIN face_not x ON x.face = f.id ORDER BY f.id";
            let mut st = ix.conn().prepare(sql)?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap()
    };
    let before = state();
    assert!(before[0].2.as_deref() == Some("Kim") && before[1].3 == before[0].1 && before[1].3.is_some(), "control: {before:?}");
    hold_index_lag(&app.store.root);
    let (own, drive) = ("bob/Pics/a.jpg".to_string(), format!("+{id}/a.jpg"));
    for (from, to) in [(&own, &drive), (&drive, &own)] {
        std::fs::rename(app.store.full(from), app.store.full(to)).unwrap();
        rescan(&ph);
        testkit::settle_async(&ph).await;
        assert_eq!(thumb(&ph, to), key, "{to} was read");
        assert_eq!(state(), before, "{from} to {to}");
    }
    let p = get(&app, "/api/photos/people", Some("bob"), &[]).await.json;
    assert_eq!((&p["people"][0]["name"], &p["people"][0]["count"]), (&json!("Kim"), &json!(1)), "{p}");
}

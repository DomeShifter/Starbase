//! One person's page in pages (card 240): faces least sure first, pictures, the chosen face,
//! and fixing many faces at once, through the real router.

use super::http::{Got, get, send};
use super::people_tests::one_picture;
use super::*;
use crate::Shared;
use crate::photos::faces::{self, Who};
use crate::photos::people_page::{PAGE_MAX, SURE_LINE, sure_values};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// `n` faces in one of Ada's pictures, all one (unnamed) person `p1`; every tenth one is
/// someone else really (far from the rest), so it is less sure.
async fn person_with(name: &str, n: usize) -> (Shared, std::path::PathBuf) {
    let embs: Vec<[f32; 4]> =
        (0..n).map(|i| if i % 10 == 3 { [0.0, 1.0, 0.0, 0.0] } else { [1.0, (i % 50) as f32 * 0.01, (i % 7) as f32 * 0.03, 0.0] }).collect();
    let (app, root, _) = one_picture(name, &embs, false).await;
    let ph = service(&app.store).unwrap();
    ph.with_db(|ix| ix.conn().execute_batch("INSERT INTO people(id, name, created) VALUES(1, '', 0); UPDATE faces SET person = 1, grp = NULL;"))
        .unwrap();
    (app, root)
}

/// Every face of `p1` through the pages: (face id, sure).
async fn all_pages(app: &Shared, sort: &str) -> (Vec<(i64, u64)>, u64) {
    let mut out = Vec::new();
    loop {
        let g = get(app, &format!("/api/photos/people/p1/faces?from={}&sort={sort}", out.len()), Some("ada"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        let total = g.json["total"].as_u64().unwrap();
        let page = g.json["faces"].as_array().unwrap();
        assert!(page.len() <= PAGE_MAX);
        if page.is_empty() {
            return (out, total);
        }
        out.extend(page.iter().map(|f| (f["face"].as_i64().unwrap(), f["sure"].as_u64().unwrap())));
    }
}

#[test]
fn a_face_far_from_the_rest_is_least_sure_and_one_face_is_sure_of_itself() {
    let mut embs: Vec<(i64, Vec<f32>)> = (0..9).map(|i| (i, vec![1.0, 0.01 * i as f32, 0.0, 0.0])).collect();
    embs.push((99, vec![0.0, 1.0, 0.0, 0.0]));
    let v = sure_values(&embs, 0.55);
    assert!(v[&99] < SURE_LINE && v[&0] >= SURE_LINE, "{v:?}");
    assert!(v.values().all(|s| *s <= 100));
    assert_eq!(sure_values(&[(7, vec![0.2, 0.4, 0.1, 0.0])], 0.55)[&7], 100);
}

#[tokio::test]
async fn faces_page_least_sure_first_with_right_totals_at_3_400_and_2500() {
    for n in [3usize, 400, 2500] {
        let (app, root) = person_with(&format!("people-page-{n}"), n).await;
        let t = Instant::now();
        let first = get(&app, "/api/photos/people/p1/faces", Some("ada"), &[]).await;
        eprintln!("{n} faces: first page in {:?}", t.elapsed());
        assert_eq!((first.status, first.json["total"].as_u64()), (200, Some(n as u64)), "{}", first.json);
        assert_eq!(first.json["faces"].as_array().unwrap().len(), n.min(PAGE_MAX));
        let (sure, total) = all_pages(&app, "sure").await;
        assert_eq!((sure.len(), total), (n, n as u64));
        let ids: std::collections::BTreeSet<i64> = sure.iter().map(|f| f.0).collect();
        assert_eq!(ids.len(), n, "every face once, none twice across pages");
        let mut sorted = sure.clone();
        sorted.sort_by_key(|f| (f.1, f.0));
        assert_eq!(sure, sorted, "least sure first, ties by id");
        // The same pages again: stable.
        assert_eq!(all_pages(&app, "sure").await.0, sure);
        let (old, _) = all_pages(&app, "old").await;
        let (new, _) = all_pages(&app, "new").await;
        assert_eq!((old.len(), new.len()), (n, n));
        assert_eq!(new.iter().rev().cloned().collect::<Vec<_>>(), old, "one picture: by id both ways");
        // The person's own answer: header numbers, and the old lists only when asked for.
        let to_check = sure.iter().filter(|f| f.1 < u64::from(SURE_LINE)).count();
        let h = get(&app, "/api/photos/people/p1?lists=0", Some("ada"), &[]).await.json;
        assert_eq!(
            (h["faces_total"].as_u64(), h["photos_total"].as_u64(), h["to_check"].as_u64()),
            (Some(n as u64), Some(1), Some(to_check as u64)),
            "{h}"
        );
        assert_eq!(h["sure_line"], u64::from(SURE_LINE));
        assert!(h.get("faces").is_none() && h.get("photos").is_none());
        let old_whole = get(&app, "/api/photos/people/p1", Some("ada"), &[]).await.json;
        assert_eq!(old_whole["faces"].as_array().unwrap().len(), n, "the old answer still works");
        if n > 3 {
            assert!(to_check > 0, "the far faces are to check");
        }
        // Card 255: check=1 keeps only the faces under the sure line, in every sort, with the right total.
        for sort in ["sure", "new", "old"] {
            let c = get(&app, &format!("/api/photos/people/p1/faces?check=1&sort={sort}"), Some("ada"), &[]).await.json;
            assert_eq!(c["total"].as_u64(), Some(to_check as u64), "{sort}: {c}");
            let faces = c["faces"].as_array().unwrap();
            assert_eq!(faces.len(), to_check.min(PAGE_MAX));
            assert!(faces.iter().all(|f| f["sure"].as_u64().unwrap() < u64::from(SURE_LINE)), "{sort}");
        }
        let ph = get(&app, "/api/photos/people/p1/photos?limit=1", Some("ada"), &[]).await.json;
        assert_eq!((ph["total"].as_u64(), ph["photos"].as_array().unwrap().len()), (Some(1), 1), "{ph}");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[tokio::test]
async fn bad_page_asks_and_strangers_are_refused() {
    let (app, root) = person_with("people-page-bad", 5).await;
    for q in ["sort=best", "from=-1", "limit=x"] {
        assert_eq!(get(&app, &format!("/api/photos/people/p1/faces?{q}"), Some("ada"), &[]).await.status, 400, "{q}");
    }
    assert_eq!(get(&app, "/api/photos/people/p1/photos?sort=sure", Some("ada"), &[]).await.status, 400);
    let big = get(&app, "/api/photos/people/p1/faces?limit=100000", Some("ada"), &[]).await;
    assert_eq!(big.json["faces"].as_array().unwrap().len(), 5);
    for u in ["/api/photos/people/p1/faces", "/api/photos/people/p1/photos", "/api/photos/people/p1?lists=0"] {
        assert_eq!(get(&app, u, Some("bob"), &[]).await.status, 404, "{u}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn profile_face_bulk_fixes_and_moving_faces_to_someone_by_name() {
    let (app, root) = person_with("people-page-fix", 12).await;
    let (faces, _) = all_pages(&app, "old").await;
    let f: Vec<i64> = faces.iter().map(|x| x.0).collect();
    assert_eq!(post(&app, "/api/photos/people/p1/name", "ada", json!({"name": "Mira"})).await.status, 200);

    // Use as profile picture: the person's own answer and the People list show it; Bob can't.
    let c = post(&app, "/api/photos/people/p1/cover", "ada", json!({"face": f[5]})).await;
    assert_eq!(c.status, 200, "{}", c.json);
    assert_eq!(get(&app, "/api/photos/people/p1?lists=0", Some("ada"), &[]).await.json["cover"]["face"], f[5]);
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!(l["people"][0]["cover"]["face"], f[5], "{l}");
    assert_eq!(post(&app, "/api/photos/people/p1/cover", "bob", json!({"face": f[5]})).await.status, 404);
    assert_eq!(post(&app, "/api/photos/people/p1/cover", "ada", json!({"face": 999_999})).await.status, 404);

    // More than 500 at once: refused (the app sends chunks).
    let many: Vec<i64> = (0..501).collect();
    assert_eq!(post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": many})).await.status, 400);

    // Not Mira, it's Theo (new): one call; sent again, nothing more happens.
    let body = json!({"faces": [f[0], f[1]], "move_to_name": "Theo Brandt"});
    let r = post(&app, "/api/photos/people/p1/remove", "ada", body.clone()).await;
    assert_eq!((r.status, r.json["changed"].clone()), (200, json!(2)), "{}", r.json);
    let theo = r.json["moved_to"].as_str().unwrap().to_string();
    let again = post(&app, "/api/photos/people/p1/remove", "ada", body).await;
    assert_eq!((again.status, again.json["changed"].clone(), again.json["moved_to"].clone()), (200, json!(0), json!(theo)));
    let t = get(&app, &format!("/api/photos/people/{theo}?lists=0"), Some("ada"), &[]).await.json;
    assert_eq!((t["name"].clone(), t["faces_total"].clone()), (json!("Theo Brandt"), json!(2)), "{t}");
    // ... and one more to the existing Theo.
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[2]], "move_to_person": theo})).await;
    assert_eq!((r.status, r.json["moved_to"].clone()), (200, json!(theo)));
    assert_eq!(get(&app, &format!("/api/photos/people/{theo}?lists=0"), Some("ada"), &[]).await.json["faces_total"], 3);
    assert_eq!(post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[3]], "move_to_person": "p1"})).await.status, 400);
    assert_eq!(post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[3]], "move_to_name": ""})).await.status, 400);

    // Hide and Not a face: idempotent too.
    for act in ["ignore", "notface"] {
        let fid = if act == "ignore" { f[3] } else { f[4] };
        for want in [1, 0] {
            let r = post(&app, &format!("/api/photos/people/p1/{act}"), "ada", json!({"faces": [fid]})).await;
            assert_eq!((r.status, r.json["changed"].clone()), (200, json!(want)), "{act}: {}", r.json);
        }
    }
    assert_eq!(get(&app, "/api/photos/people/p1?lists=0", Some("ada"), &[]).await.json["faces_total"], 7);
    let _ = std::fs::remove_dir_all(root);
}

/// (hidden groups, "not this person" rows) among faces in `state`.
fn hidden_shape(app: &Shared, state: i64) -> (i64, i64) {
    service(&app.store)
        .unwrap()
        .with_db(|ix| {
            let c = ix.conn();
            Ok::<_, rusqlite::Error>((
                c.query_row("SELECT count(DISTINCT grp) FROM faces WHERE hidden = ?1", [state], |r| r.get(0))?,
                c.query_row("SELECT count(*) FROM face_not", [], |r| r.get(0))?,
            ))
        })
        .unwrap()
}

#[tokio::test]
async fn todays_hide_of_a_person_with_over_500_faces_still_works_and_stays_one_group() {
    // Review 1: today's app sends every face to people/faces/ignore in one call.
    let (app, root) = person_with("people-page-hide600", 600).await;
    let ids: Vec<i64> = all_pages(&app, "old").await.0.iter().map(|x| x.0).collect();
    let r = post(&app, "/api/photos/people/faces/ignore", "ada", json!({"faces": ids})).await;
    assert_eq!((r.status, r.json["changed"].clone()), (200, json!(600)), "{}", r.json);
    assert_eq!(hidden_shape(&app, faces::IGNORED), (1, 0));
    // Sent again (a lost reply): nothing more, no 404.
    let r = post(&app, "/api/photos/people/faces/ignore", "ada", json!({"faces": ids})).await;
    assert_eq!((r.status, r.json["changed"].clone()), (200, json!(0)), "{}", r.json);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn whole_person_hide_is_one_call_one_group_and_safe_to_send_again() {
    // Review 5: no faces named = the whole person, server-side, not capped at 500.
    let (app, root) = person_with("people-page-hidewhole", 600).await;
    let r = post(&app, "/api/photos/people/p1/notface", "ada", json!({})).await;
    assert_eq!((r.status, r.json["changed"].clone()), (200, json!(600)), "{}", r.json);
    assert_eq!(hidden_shape(&app, faces::NOT_FACE), (1, 0));
    // Review 3: the person has no faces left; sending again is not an error.
    for body in [json!({}), json!({"faces": [1, 2]})] {
        let r = post(&app, "/api/photos/people/p1/notface", "ada", body).await;
        assert_eq!((r.status, r.json["changed"].clone()), (200, json!(0)), "{}", r.json);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn remove_moves_only_faces_still_there_and_resends_after_the_person_emptied_are_safe() {
    let (app, root) = person_with("people-page-race", 3).await;
    let f: Vec<i64> = all_pages(&app, "old").await.0.iter().map(|x| x.0).collect();
    assert_eq!(post(&app, "/api/photos/people/p1/name", "ada", json!({"name": "Mira"})).await.status, 200);
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[0]], "move_to_name": "Theo"})).await;
    let theo = r.json["moved_to"].as_str().unwrap().to_string();
    let Some(Who::Person(t)) = Who::parse(&theo) else { panic!("{theo}") };
    // Review 2: a face that left `who` before the change ran (another request) is not moved
    // nor un-hidden, and is not counted.
    let ph = service(&app.store).unwrap();
    let (r, left) = ph.with_db(|ix| crate::photos::people_page::remove_and_move(ix, Who::Person(1), &[f[0]], None, "ada", "")).unwrap();
    assert_eq!((r.faces.len(), r.record, left), (0, None, 1));
    let (r, left) = ph
        .with_db(|ix| {
            crate::photos::people_page::remove_and_move(
                ix,
                Who::Person(1),
                &[f[0], f[1]],
                Some(&crate::photos::people_page::MoveTo::Person(t)),
                "ada",
                "",
            )
        })
        .unwrap();
    assert_eq!((r.faces, r.to, left), (vec![f[1]], Some(t), 1));
    // Review 3: the last face leaves; the same chunk sent again is fine.
    let body = json!({"faces": [f[2]]});
    assert_eq!(post(&app, "/api/photos/people/p1/remove", "ada", body.clone()).await.json["changed"], 1);
    let again = post(&app, "/api/photos/people/p1/remove", "ada", body).await;
    assert_eq!((again.status, again.json["changed"].clone()), (200, json!(0)), "{}", again.json);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn chunks_moved_to_a_new_name_land_on_one_person_and_resends_say_where() {
    // Review 4: chunk 1 by name, chunk 2 by the same name (or the returned id): one Theo.
    let (app, root) = person_with("people-page-chunkname", 6).await;
    let f: Vec<i64> = all_pages(&app, "old").await.0.iter().map(|x| x.0).collect();
    let mut seen = Vec::new();
    for chunk in [&f[0..2], &f[2..4], &f[0..2]] {
        let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": chunk, "move_to_name": "Theo"})).await;
        assert_eq!(r.status, 200, "{}", r.json);
        seen.push(r.json["moved_to"].as_str().unwrap().to_string());
    }
    assert!(seen.iter().all(|t| *t == seen[0]), "{seen:?}");
    let t = get(&app, &format!("/api/photos/people/{}?lists=0", seen[0]), Some("ada"), &[]).await.json;
    assert_eq!(t["faces_total"], 4, "{t}");
    // Version changes when the faces change (review 6), and every page carries it.
    let v1 = get(&app, "/api/photos/people/p1/faces", Some("ada"), &[]).await.json["version"].clone();
    post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[4]]})).await;
    let v2 = get(&app, "/api/photos/people/p1/faces", Some("ada"), &[]).await.json["version"].clone();
    assert!(v1.is_string() && v1 != v2, "{v1} {v2}");
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn undo_gives_faces_back_and_a_picture_takes_only_this_persons_faces() {
    let (app, root) = person_with("people-page-undo", 8).await;
    let (faces, _) = all_pages(&app, "old").await;
    let f: Vec<i64> = faces.iter().map(|x| x.0).collect();
    assert_eq!(post(&app, "/api/photos/people/p1/name", "ada", json!({"name": "Mira"})).await.status, 200);
    let total = |app: Shared| async move { get(&app, "/api/photos/people/p1?lists=0", Some("ada"), &[]).await.json["faces_total"].clone() };

    // Remove (the answer lists the faces), Hide, Not a face: Undo brings each back.
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"faces": [f[0], f[1]], "send": "a"})).await;
    assert_eq!(r.json["faces"], json!([f[0], f[1]]), "{}", r.json);
    assert_eq!(post(&app, "/api/photos/people/p1/ignore", "ada", json!({"faces": [f[2]], "send": "b"})).await.status, 200);
    assert_eq!(post(&app, "/api/photos/people/p1/notface", "ada", json!({"faces": [f[3]], "send": "c"})).await.status, 200);
    assert_eq!(total(app.clone()).await, json!(4));
    let t = post(&app, "/api/photos/people/undo", "bob", json!({"sends": ["a", "b", "c"]})).await;
    assert_eq!((t.json["back"].clone(), total(app.clone()).await), (json!(0), json!(4)), "not Bob's: {}", t.json);
    let t = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["a", "b", "c"]})).await;
    assert_eq!((t.status, t.json), (200, json!({"back": 4, "left": 0, "yes": 0, "early": 0})));
    assert_eq!(total(app.clone()).await, json!(8));
    // A page from before card 666 sent the faces themselves: refused, whatever they are now.
    let t = post(&app, "/api/photos/people/p1/take", "ada", json!({"faces": [f[0]]})).await;
    assert_eq!((t.status, t.json["error"].as_str()), (409, Some("Reload this page to undo that.")));

    // "Mira isn't in these…": every face of hers in the picture leaves, by picture id.
    let pic = get(&app, "/api/photos/people/p1/photos", Some("ada"), &[]).await.json["photos"][0]["id"].as_str().unwrap().to_string();
    let r = post(&app, "/api/photos/people/p1/remove", "ada", json!({"photos": [pic]})).await;
    assert_eq!((r.status, r.json["changed"].clone()), (200, json!(8)), "{}", r.json);
    let _ = std::fs::remove_dir_all(root);
}

/// Card 255: "Yes, this is Sam": confirmed faces stop counting as to-check, one or many, Undo brings them back,
/// they stay confirmed across a fresh read (what a rescan does), and another person's face is refused.
#[tokio::test]
async fn confirmed_faces_are_no_longer_to_check() {
    let (app, root) = person_with("people-confirm", 25).await;
    let count = |app: Shared| async move { get(&app, "/api/photos/people/p1?lists=0", Some("ada"), &[]).await.json["to_check"].as_u64().unwrap() };
    let first = |app: Shared, n: usize| async move {
        let j = get(&app, &format!("/api/photos/people/p1/faces?check=1&limit={n}"), Some("ada"), &[]).await.json;
        j["faces"].as_array().unwrap().iter().map(|f| f["face"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    let start = count(app.clone()).await;
    assert!(start >= 3, "the far faces are to check: {start}");
    let ids = first(app.clone(), 3).await;
    let r = post(&app, "/api/photos/people/p1/confirm", "ada", json!({"faces": [ids[0]], "send": "one"})).await;
    assert_eq!((r.status, count(app.clone()).await), (200, start - 1), "{}", r.json);
    let r = post(&app, "/api/photos/people/p1/confirm", "ada", json!({"faces": [ids[0], ids[1], ids[2]], "send": "two"})).await;
    assert_eq!((r.status, count(app.clone()).await), (200, start - 3), "{}", r.json);
    // Sent again: nothing more changes.
    assert_eq!(post(&app, "/api/photos/people/p1/confirm", "ada", json!({"faces": [ids[0]]})).await.json["changed"], json!(0));
    // The to-check list no longer holds them, and a face is sure (100) when confirmed.
    let left = first(app.clone(), 200).await;
    assert!(ids.iter().all(|i| !left.contains(i)) && left.len() as u64 == start - 3);
    let all = get(&app, "/api/photos/people/p1/faces?limit=200", Some("ada"), &[]).await.json;
    let sure = |id: i64| all["faces"].as_array().unwrap().iter().find(|f| f["face"] == json!(id)).unwrap()["sure"].clone();
    assert_eq!(sure(ids[0]), json!(100));
    // Undo.
    // Undo of the second Yes takes back only what that one confirmed, not the face of the first.
    let r = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["two"]})).await;
    assert_eq!((r.json["back"].clone(), count(app.clone()).await), (json!(2), start - 1), "{}", r.json);
    let r = post(&app, "/api/photos/people/undo", "ada", json!({"sends": ["one"]})).await;
    assert_eq!((r.status, count(app.clone()).await), (200, start), "{}", r.json);
    // Card 651: "Confirm all" is gone; an old open page that still asks is told so, and nothing is confirmed.
    let r = post(&app, "/api/photos/people/p1/confirm", "ada", json!({"all": true})).await;
    assert_eq!((r.status, r.json["error"].as_str()), (400, Some("Reload this page to confirm faces.")), "{}", r.json);
    assert_eq!(count(app.clone()).await, start);
    // Not a face of this person, nobody's, or someone else's account: refused.
    assert_eq!(post(&app, "/api/photos/people/p1/confirm", "ada", json!({"faces": [999_999]})).await.status, 404);
    assert_ne!(post(&app, "/api/photos/people/p1/confirm", "bob", json!({"faces": [ids[0]]})).await.status, 200);
    assert_eq!(count(app.clone()).await, start);
    let _ = std::fs::remove_dir_all(root);
}

/// Card 607: the person's pictures say which ones I starred (mine only), so Favourite on their page
/// knows what to turn on or off and its Undo takes back no star that was there before.
#[tokio::test]
async fn a_persons_pictures_carry_my_stars_and_nobody_elses() {
    let (app, root) = person_with("people-page-stars", 2).await;
    let stars = |app: Shared| async move {
        let mut out = Vec::new();
        for uri in ["/api/photos/people/p1", "/api/photos/people/p1/photos"] {
            out.push(get(&app, uri, Some("ada"), &[]).await.json["photos"][0]["starred"].clone());
        }
        out
    };
    let pic = get(&app, "/api/photos/people/p1", Some("ada"), &[]).await.json["photos"][0]["id"].as_str().unwrap().to_string();
    let bob = crate::auth::User { username: "bob".into(), name: "Bob".into(), colour: String::new(), owner: false, id: String::new() };
    crate::spaces::set_star(&app.store, &bob, &format!("f:{pic}"), true).unwrap();
    assert_eq!(stars(app.clone()).await, [json!(false), json!(false)], "Bob's star is his own");
    assert_eq!(post(&app, &format!("/api/files/{pic}/star"), "ada", json!({"on": true})).await.status, 200);
    assert_eq!(stars(app.clone()).await, [json!(true), json!(true)]);
    assert_eq!(post(&app, &format!("/api/files/{pic}/star"), "ada", json!({"on": false})).await.status, 200);
    assert_eq!(stars(app.clone()).await, [json!(false), json!(false)]);
    let _ = std::fs::remove_dir_all(root);
}

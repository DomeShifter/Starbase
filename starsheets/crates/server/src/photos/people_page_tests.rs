//! One person's page in pages (card 240): faces least sure first, pictures, the chosen face,
//! and fixing many faces at once, through the real router.

use super::http::{Got, get, send};
use super::people_tests::one_picture;
use super::*;
use crate::Shared;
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
    assert_eq!((again.status, again.json["changed"].clone(), again.json["moved_to"].clone()), (200, json!(0), Value::Null));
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

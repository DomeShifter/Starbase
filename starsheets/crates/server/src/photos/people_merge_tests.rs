//! People merges through the router as family accounts (not the owner): batch merge, the merge
//! record, undo (only the caller's latest; after a regroup; refused after a hand move), all or
//! nothing, names per account, and "alike".

use super::http::{Got, get, send};
use super::*;
use crate::photos::faces::{self, Found, Kept};
use crate::{Shared, auth};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn face(e: [f32; 4], x: f32) -> Found {
    Found { x, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() }
}

/// Face ids by role.
struct Ids {
    x1: i64,
    y1: i64,
    l: i64,
    z: i64,
}

/// Ada and Bob (family; "boss" is the owner) each have copies of the same three pictures:
/// group gX (2 faces, 2 pictures), group gY (2 faces, 2 pictures), loose fL, loose fZ (a bit
/// like Y).
async fn setup(what: &str) -> (Shared, std::sync::Arc<super::Photos>, Ids) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (i, (w, h)) in [(60, 40), (40, 60), (50, 50)].into_iter().enumerate() {
        for d in ["ada/Pics", "bob/Mine"] {
            let p = format!("{d}/{i}.jpg");
            std::fs::create_dir_all(s.full(&p).parent().unwrap()).unwrap();
            std::fs::write(s.full(&p), jpeg(&halves(w, h))).unwrap();
        }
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
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < 6 {
        assert!(t.elapsed() < Duration::from_secs(20), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let model = ph.face_model().to_string();
    let thumbs: Vec<String> =
        ph.with_db(faces::thumb_paths).unwrap().into_iter().map(|(t, _)| t).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    assert_eq!(thumbs.len(), 3);
    let plan: [&[Found]; 3] = [
        &[face([1.0, 0.0, 0.0, 0.0], 0.0), face([0.0, 1.0, 0.0, 0.0], 0.3), face([0.0, 0.0, 0.0, 1.0], 0.6)],
        &[face([1.0, 0.02, 0.0, 0.0], 0.0), face([0.02, 1.0, 0.0, 0.0], 0.3)],
        &[face([0.0, 0.4, 0.9165, 0.0], 0.0)],
    ];
    for (t, f) in thumbs.iter().zip(plan) {
        ph.with_db(|ix| faces::keep(ix, t, &model, f)).unwrap();
    }
    let ids: Vec<i64> = ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT id FROM faces ORDER BY id").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    });
    assert_eq!(ids.len(), 6);
    let (x1, y1, l, x2, y2, z) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]);
    ph.with_db(|ix| {
        let c = ix.conn();
        c.execute("UPDATE faces SET person = NULL, suggest = NULL, grp = NULL", []).unwrap();
        c.execute("UPDATE faces SET grp = ?1 WHERE id IN (?1, ?2)", [x1, x2]).unwrap();
        c.execute("UPDATE faces SET grp = ?1 WHERE id IN (?1, ?2)", [y1, y2]).unwrap();
    });
    (app, ph, Ids { x1, y1, l, z })
}

/// The list as (id, name, count), named then unnamed.
async fn list(app: &Shared, who: &str) -> Vec<(String, String, u64)> {
    let v = get(app, "/api/photos/people", Some(who), &[]).await.json;
    let mut out = Vec::new();
    for k in ["people", "groups"] {
        for c in v[k].as_array().unwrap() {
            out.push((c["id"].as_str().unwrap().into(), c["name"].as_str().unwrap().into(), c["count"].as_u64().unwrap()));
        }
    }
    out
}

async fn name(app: &Shared, who: &str, id: &str, n: &str) -> String {
    let r = post(app, &format!("/api/photos/people/{id}/name"), who, json!({"name": n})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    r.json["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_batch_merge_is_one_record_and_undo_puts_back_the_exact_list() {
    let (app, ph, ids) = setup("merge-batch").await;
    let (gx, fl) = (format!("g{}", ids.x1), format!("f{}", ids.l));
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    let (ada0, bob0) = (list(&app, "ada").await, list(&app, "bob").await);
    assert_eq!(ada0.len(), 4, "{ada0:?}");

    // Person + group + loose face into a group: the named one is kept.
    let r = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [sam, fl], "into": gx})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["person"], sam.as_str());
    assert_eq!(r.json["pictures"], 2);
    let m = r.json["merge"].as_i64().unwrap();
    let ada1 = list(&app, "ada").await;
    assert_eq!(ada1, vec![(sam.clone(), "Sam".into(), 2), (format!("f{}", ids.z), String::new(), 1)]);
    assert!(list(&app, "bob").await.contains(&(sam.clone(), "Samuel".into(), 2)));

    // The record round trip: what it moved, nothing deleted (the kept person is Sam).
    let kept: String = ph.with_db(|ix| ix.conn().query_row("SELECT kept FROM merges WHERE id = ?1", [m], |r| r.get(0))).unwrap();
    let k: Kept = serde_json::from_str(&kept).unwrap();
    assert_eq!(serde_json::to_string(&k).unwrap(), kept);
    let mut moved: Vec<i64> = k.faces.iter().map(|f| f.0).collect();
    moved.sort();
    assert_eq!(moved.len(), 3, "both X faces and the loose one: {k:?}");
    assert!(moved.contains(&ids.l) && moved.contains(&ids.x1));
    assert_eq!((k.people.len(), k.made), (0, None));

    // Only Ada may undo it; then both lists are exactly as before; never twice.
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "bob", json!({})).await.status, 404);
    let u = post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(list(&app, "ada").await, ada0);
    assert_eq!(list(&app, "bob").await, bob0);
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 409);
    // Bad input.
    assert_eq!(post(&app, "/api/photos/people/merge", "ada", json!({"ids": [gx], "into": gx})).await.status, 400);
    assert_eq!(post(&app, "/api/photos/people/merge", "ada", json!({"ids": ["g999999"], "into": gx})).await.status, 404);
}

#[tokio::test]
async fn names_stay_per_account_through_a_merge_and_its_undo() {
    let (app, ph, ids) = setup("merge-names").await;
    let mae = name(&app, "ada", &format!("g{}", ids.x1), "Mae").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    name(&app, "bob", &sam, "Samuel").await;
    let (pm, ps): (i64, i64) = (mae[1..].parse().unwrap(), sam[1..].parse().unwrap());
    ph.with_db(|ix| ix.conn().execute("INSERT INTO face_not(face, person) VALUES(?1, ?2)", [ids.z, ps])).unwrap();
    let (ada0, bob0) = (list(&app, "ada").await, list(&app, "bob").await);

    let r = post(&app, &format!("/api/photos/people/{sam}/merge"), "ada", json!({"into": mae})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let m = r.json["merge"].as_i64().unwrap();
    // Ada keeps her name; Bob had none for Mae, so he takes his name for Sam.
    assert!(list(&app, "ada").await.contains(&(mae.clone(), "Mae".into(), 2)));
    assert!(list(&app, "bob").await.contains(&(mae.clone(), "Samuel".into(), 2)));
    let not = |p: i64| {
        ph.with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM face_not WHERE face = ?1 AND person = ?2", [ids.z, p], |r| r.get::<_, i64>(0)))
            .unwrap()
    };
    assert_eq!((not(ps), not(pm)), (0, 1));

    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    assert_eq!(list(&app, "ada").await, ada0);
    assert_eq!(list(&app, "bob").await, bob0);
    assert_eq!((not(ps), not(pm)), (1, 0));
}

#[tokio::test]
async fn undo_is_only_for_the_latest_survives_a_regroup_and_refuses_after_a_hand_move() {
    let (app, ph, ids) = setup("merge-undo").await;
    let (gx, gy, fl, fz) = (format!("g{}", ids.x1), format!("g{}", ids.y1), format!("f{}", ids.l), format!("f{}", ids.z));
    let r1 = post(&app, &format!("/api/photos/people/{fl}/merge"), "ada", json!({"into": gx})).await;
    assert_eq!(r1.status, 200, "{}", r1.json);
    let (p1, m1) = (r1.json["id"].as_str().unwrap().to_string(), r1.json["merge"].as_i64().unwrap());
    let r2 = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [gy], "into": fz})).await;
    assert_eq!(r2.status, 200, "{}", r2.json);
    let m2 = r2.json["merge"].as_i64().unwrap();

    let refused = post(&app, &format!("/api/photos/people/merges/{m1}/undo"), "ada", json!({})).await;
    assert_eq!(refused.status, 409, "not the latest: {}", refused.json);
    // A regroup never moves faces put with a person by hand: the undo still works.
    faces::regroup(ph.db_lock(), ph.face_model()).unwrap();
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m2}/undo"), "ada", json!({})).await.status, 200);
    let l = list(&app, "ada").await;
    assert!(l.contains(&(gy.clone(), String::new(), 2)) && l.contains(&(fz.clone(), String::new(), 1)), "{l:?}");

    // Every face of the first merge moved by hand since: nothing left to put back.
    let faces: Vec<i64> = ph.with_db(|ix| {
        let mut st = ix.conn().prepare("SELECT id FROM faces WHERE person = ?1").unwrap();
        st.query_map([p1[1..].parse::<i64>().unwrap()], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    });
    assert_eq!(faces.len(), 3);
    assert_eq!(post(&app, &format!("/api/photos/people/{p1}/remove"), "ada", json!({"faces": faces})).await.status, 200);
    let r = post(&app, &format!("/api/photos/people/merges/{m1}/undo"), "ada", json!({})).await;
    assert_eq!((r.status, r.json["error"].as_str().unwrap_or(&r.json.to_string()).contains("changed since")), (409, true), "{}", r.json);
}

#[tokio::test]
async fn a_merge_that_fails_half_way_changes_nothing() {
    let (app, ph, ids) = setup("merge-fail").await;
    let sam = name(&app, "ada", &format!("g{}", ids.y1), "Sam").await;
    let before = list(&app, "ada").await;
    // The record is written last: failing it must undo every face already moved.
    ph.with_db(|ix| ix.conn().execute_batch("CREATE TEMP TRIGGER boom BEFORE INSERT ON merges BEGIN SELECT RAISE(ABORT, 'boom'); END;")).unwrap();
    let r = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [format!("g{}", ids.x1), format!("f{}", ids.l)], "into": sam})).await;
    assert_eq!(r.status, 500);
    assert_eq!(list(&app, "ada").await, before);
    ph.with_db(|ix| ix.conn().execute_batch("DROP TRIGGER boom")).unwrap();
    assert_eq!(post(&app, "/api/photos/people/merge", "ada", json!({"ids": [format!("f{}", ids.l)], "into": sam})).await.status, 200);
}

#[tokio::test]
async fn a_yes_to_same_person_is_a_merge_that_can_be_undone() {
    let (app, ph, ids) = setup("merge-same").await;
    let mae = name(&app, "ada", &format!("g{}", ids.x1), "Mae").await;
    ph.with_db(|ix| ix.conn().execute("UPDATE faces SET suggest = ?1 WHERE id = ?2", [mae[1..].parse::<i64>().unwrap(), ids.z])).unwrap();
    let before = list(&app, "ada").await;
    let r = post(&app, &format!("/api/photos/people/{mae}/same"), "ada", json!({"face": ids.z, "yes": true})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let m = r.json["merge"].as_i64().expect("a merge record");
    assert!(list(&app, "ada").await.contains(&(mae.clone(), "Mae".into(), 3)));
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    assert_eq!(list(&app, "ada").await, before);
    let sug: Option<i64> = ph.with_db(|ix| ix.conn().query_row("SELECT suggest FROM faces WHERE id = ?1", [ids.z], |r| r.get(0))).unwrap();
    assert!(sug.is_some(), "the question comes back");
}

#[tokio::test]
async fn alike_lists_the_most_alike_first() {
    let (app, _ph, ids) = setup("merge-alike").await;
    let r = get(&app, &format!("/api/photos/people/g{}/alike", ids.y1), Some("bob"), &[]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let a = r.json.as_array().unwrap();
    let order: Vec<&str> = a.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(order.len(), 3, "everyone but itself: {order:?}");
    assert_eq!(order[0], format!("f{}", ids.z), "{}", r.json);
    assert!(order.contains(&format!("g{}", ids.x1).as_str()) && order.contains(&format!("f{}", ids.l).as_str()));
    let sims: Vec<f64> = a.iter().map(|c| c["sim"].as_f64().unwrap()).collect();
    assert!(sims.windows(2).all(|w| w[0] >= w[1]), "{sims:?}");
    assert!(a[0]["cover"].is_object() && a[0]["count"] == 1);
    assert_eq!(get(&app, "/api/photos/people/g999999/alike", Some("ada"), &[]).await.status, 404);
}

/// Card 210: from a not-named page, tick two named people and a group: one call keeps the first
/// named one, the other's name goes; one Undo puts back every entry and both names.
#[tokio::test]
async fn ticking_several_named_and_unnamed_is_one_merge_and_one_undo() {
    let (app, _ph, ids) = setup("merge-several").await;
    let janice = name(&app, "ada", &format!("g{}", ids.y1), "Janice Hyde").await;
    let pauline = name(&app, "ada", &format!("f{}", ids.l), "Pauline").await;
    let (gx, fz) = (format!("g{}", ids.x1), format!("f{}", ids.z));
    let before = list(&app, "ada").await;
    assert_eq!(before.len(), 4, "{before:?}");

    // The body the picker sends: into = Janice, ids = [the page, Pauline, the group].
    let r = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [fz, pauline, gx], "into": janice})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["person"], janice.as_str());
    assert_eq!(r.json["pictures"], 3);
    let after = list(&app, "ada").await;
    assert_eq!(after, vec![(janice.clone(), "Janice Hyde".into(), 3)]);

    let m = r.json["merge"].as_i64().unwrap();
    assert_eq!(post(&app, &format!("/api/photos/people/merges/{m}/undo"), "ada", json!({})).await.status, 200);
    let back = list(&app, "ada").await;
    assert_eq!(back, before, "every entry and Pauline's name are back");
    assert!(back.iter().any(|(_, n, _)| n == "Pauline"));
}

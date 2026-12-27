//! Two accounts with the same pictures share their faces: what one of them hides, marks, takes out,
//! merges or undoes leaves the names the other one gave alone (others.rs), and says how many faces
//! it left. With one account everything is as it was.

use std::collections::{BTreeMap, HashMap};

use rusqlite::params;
use serde_json::{Value, json};

use super::people_merge_tests::{Ids, list, name, post, setup};
use super::people_undo_tests::{Ix, M, open, rng};
use crate::Shared;
use crate::photos::Photos;
use crate::photos::faces::{self, Found, Undo, Who};
use crate::photos::people_page::MoveTo;

/// Everything about faces and names, for "nothing changed".
fn rows(ph: &Photos) -> Vec<String> {
    ph.with_db(|ix| {
        let mut out = Vec::new();
        for sql in [
            "SELECT json_array('face', id, person, auto, grp, suggest, hidden) FROM faces ORDER BY id",
            "SELECT json_array('name', person, user, name) FROM person_names ORDER BY person, user",
            "SELECT json_array('not', face, person) FROM face_not ORDER BY face, person",
            "SELECT json_array('person', id) FROM people ORDER BY id",
            "SELECT json_array('lines', COUNT(*)) FROM decision_line",
            "SELECT json_array('records', COUNT(*)) FROM merges",
        ] {
            let mut st = ix.conn().prepare(sql)?;
            out.extend(st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok::<_, rusqlite::Error>(out)
    })
    .unwrap()
}

/// The faces of person `key` ("p7").
fn of(ph: &Photos, key: &str) -> Vec<i64> {
    ph.with_db(|ix| faces::ids_of(ix.conn(), Who::parse(key).unwrap())).unwrap()
}

fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(-1)
}

/// Ada no longer has the picture that face `id` is in; Bob still does.
fn only_bobs(ph: &Photos, id: i64) {
    let gone = ph
        .with_db(|ix| {
            ix.conn().execute("DELETE FROM photos WHERE path LIKE 'ada/%' AND COALESCE(thumb, hash) = (SELECT thumb FROM faces WHERE id = ?1)", [id])
        })
        .unwrap();
    assert_eq!(gone, 1);
}

/// Ada calls the first group Mum. (app, Photos, faces by role, Mum's key, her two faces)
async fn mum(what: &str) -> (Shared, std::sync::Arc<Photos>, Ids, String, Vec<i64>) {
    let (app, ph, ids) = setup(what).await;
    let p = name(&app, "ada", &format!("g{}", ids.x1), "Mum").await;
    let f = of(&ph, &p);
    assert_eq!(f.len(), 2);
    (app, ph, ids, p, f)
}

#[tokio::test]
async fn hide_not_a_face_and_take_out_leave_faces_another_account_named() {
    let (app, ph, _, p, f) = mum("others-leave").await;
    let (before, hers) = (rows(&ph), list(&app, "ada").await);
    for (url, body) in [
        (format!("{p}/ignore"), json!({})),
        (format!("{p}/ignore"), json!({"faces": f})),
        (format!("{p}/notface"), json!({"faces": f})),
        (format!("{p}/remove"), json!({"faces": f})),
        (format!("{p}/remove"), json!({"faces": f, "move_to_name": "Eva"})),
        ("faces/ignore".into(), json!({"faces": f})),
        ("faces/notface".into(), json!({"faces": f})),
    ] {
        let r = post(&app, &format!("/api/photos/people/{url}"), "bob", body).await;
        assert_eq!((r.status, n(&r.json, "changed"), n(&r.json, "left"), n(&r.json, "theirs")), (200, 0, 2, 2), "{url}: {}", r.json);
        assert!(!r.json.to_string().contains("Mum") && !r.json.to_string().contains("ada"), "{}", r.json);
        assert_eq!(rows(&ph), before, "{url}");
    }
    assert_eq!(list(&app, "ada").await, hers);
    // Ada herself may do all of it, as before.
    let r = post(&app, &format!("/api/photos/people/{p}/ignore"), "ada", json!({})).await;
    assert_eq!((r.status, n(&r.json, "changed"), n(&r.json, "left"), n(&r.json, "theirs")), (200, 2, 0, 0), "{}", r.json);
}

/// A picture that only Bob has is his to correct, whoever named the person in it.
#[tokio::test]
async fn a_face_in_a_picture_only_i_have_is_mine() {
    let (app, ph, _, p, f) = mum("others-own").await;
    only_bobs(&ph, f[1]);
    let r = post(&app, &format!("/api/photos/people/{p}/remove"), "bob", json!({"faces": f})).await;
    assert_eq!((n(&r.json, "changed"), n(&r.json, "left"), n(&r.json, "theirs")), (1, 1, 1), "{}", r.json);
    assert_eq!((r.json["faces"].clone(), of(&ph, &p)), (json!([f[1]]), vec![f[0]]));
}

/// A picture of the same content that Ada edited (another key) is still her picture.
#[tokio::test]
async fn an_edited_copy_is_still_her_picture() {
    let (app, ph, _, p, f) = mum("others-edited").await;
    let turned = ph.with_db(|ix| ix.conn().execute("UPDATE photos SET thumb = 'turned' WHERE path LIKE 'ada/%'", [])).unwrap();
    assert_eq!(turned, 3);
    ph.with_db(|ix| {
        ix.conn()
            .execute("UPDATE faces SET hash = (SELECT hash FROM photos p WHERE p.path LIKE 'bob/%' AND COALESCE(p.thumb, p.hash) = faces.thumb)", [])
    })
    .unwrap();
    let r = post(&app, &format!("/api/photos/people/{p}/ignore"), "bob", json!({})).await;
    assert_eq!((n(&r.json, "changed"), n(&r.json, "theirs"), of(&ph, &p)), (0, 2, f), "{}", r.json);
}

/// Someone who named the person may take a wrong face out, move it or say it is not a face, whether it
/// was put there by hand or by the computer; hiding stays closed. Undo puts it back.
#[tokio::test]
async fn whoever_named_the_person_takes_a_wrong_face_out() {
    let (app, ph, ids, p, f) = mum("others-correct").await;
    // Only Ada named her: Bob names her first, then he can.
    assert_eq!(n(&post(&app, &format!("/api/photos/people/{p}/remove"), "bob", json!({"faces": [f[0]]})).await.json, "theirs"), 1);
    name(&app, "bob", &p, "Mother").await;
    ph.with_db(|ix| {
        ix.conn().execute("UPDATE faces SET person = ?1, auto = 1, grp = NULL WHERE id = ?2", params![p[1..].parse::<i64>().unwrap(), ids.z])
    })
    .unwrap();
    for (k, (who, act, face, body)) in [
        ("bob", "remove", f[0], json!({})),
        ("ada", "remove", f[0], json!({})),
        ("bob", "remove", ids.z, json!({"move_to_name": "Eva"})),
        ("ada", "remove", ids.z, json!({})),
        ("bob", "notface", f[0], json!({})),
        ("ada", "notface", ids.z, json!({})),
    ]
    .into_iter()
    .enumerate()
    {
        let hide = post(&app, &format!("/api/photos/people/{p}/ignore"), who, json!({"faces": [face]})).await;
        assert_eq!((n(&hide.json, "changed"), n(&hide.json, "theirs")), (0, 1), "{who}: {}", hide.json);
        let before = rows(&ph);
        let mut b = body;
        (b["faces"], b["send"]) = (json!([face]), json!(format!("press{k}")));
        let r = post(&app, &format!("/api/photos/people/{p}/{act}"), who, b).await;
        assert_eq!((n(&r.json, "changed"), n(&r.json, "left"), n(&r.json, "theirs")), (1, 0, 0), "{who}: {}", r.json);
        assert!(!of(&ph, &p).contains(&face));
        let u = post(&app, "/api/photos/people/undo", who, json!({"sends": [format!("press{k}")]})).await;
        assert_eq!((n(&u.json, "back"), n(&u.json, "left")), (1, 0), "{who}: {}", u.json);
        let only = |v: Vec<String>| v.into_iter().filter(|l| !l.contains("lines") && !l.contains("records")).collect::<Vec<_>>();
        assert_eq!(only(rows(&ph)), only(before), "{who}");
    }
}

/// "Not a face" on a whole person (a card's menu sends no faces) is not a correction: when both named
/// her it leaves the other one's faces, as Hide does. Faces that were picked still go.
#[tokio::test]
async fn not_a_face_on_a_whole_person_leaves_what_another_account_named() {
    let (app, ph, _, p, f) = mum("others-whole").await;
    name(&app, "bob", &p, "Mother").await;
    let (before, hers) = (rows(&ph), list(&app, "ada").await);
    let r = post(&app, &format!("/api/photos/people/{p}/notface"), "bob", json!({})).await;
    assert_eq!((r.status, n(&r.json, "changed"), n(&r.json, "left"), n(&r.json, "theirs")), (200, 0, 2, 2), "{}", r.json);
    assert_eq!((rows(&ph), list(&app, "ada").await), (before, hers));
    // What only Bob has goes, and the same press sent again says the same.
    only_bobs(&ph, f[1]);
    for _ in 0..2 {
        let r = post(&app, &format!("/api/photos/people/{p}/notface"), "bob", json!({"send": "whole"})).await;
        assert_eq!((n(&r.json, "changed"), n(&r.json, "left"), n(&r.json, "theirs")), (1, 1, 1), "{}", r.json);
        assert_eq!(of(&ph, &p), vec![f[0]]);
    }
    let r = post(&app, &format!("/api/photos/people/{p}/notface"), "bob", json!({"faces": [f[0]]})).await;
    assert_eq!((n(&r.json, "changed"), n(&r.json, "theirs"), of(&ph, &p).len()), (1, 0, 0), "{}", r.json);
}

/// Two people that another account gave two names stay two; the rest of the merge is done.
#[tokio::test]
async fn a_merge_never_joins_two_people_another_account_named() {
    let (app, ph, ids, mum, _) = mum("others-merge").await;
    let dad = name(&app, "ada", &format!("g{}", ids.y1), "Dad").await;
    name(&app, "bob", &mum, "Mum").await;
    let (before, hers) = (rows(&ph), list(&app, "ada").await);
    for (url, body) in [("merge".to_string(), json!({"ids": [dad], "into": mum})), (format!("{dad}/merge"), json!({"into": mum}))] {
        let r = post(&app, &format!("/api/photos/people/{url}"), "bob", body).await;
        let said = "Someone else has named these as two people.";
        assert_eq!((r.status, r.json["error"].as_str()), (409, Some(said)), "{}", r.json);
        assert_eq!(rows(&ph), before);
    }
    // With a third one: that one is joined, and the answer says one was left.
    let l = format!("f{}", ids.l);
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [dad, l], "into": mum})).await;
    assert_eq!((r.status, n(&r.json, "left"), n(&r.json, "theirs"), r.json["person"].as_str()), (200, 1, 1, Some(mum.as_str())), "{}", r.json);
    assert_eq!((of(&ph, &mum).len(), of(&ph, &dad).len()), (3, 2));
    let now = list(&app, "ada").await;
    assert!(hers.iter().filter(|x| x.1 == "Dad").all(|x| now.contains(x)), "{now:?}");
    // Ada may join her own two.
    let r = post(&app, "/api/photos/people/merge", "ada", json!({"ids": [dad], "into": mum})).await;
    assert_eq!((r.status, n(&r.json, "left"), n(&r.json, "theirs")), (200, 0, 0), "Bob named only one of them: {}", r.json);
}

/// Joining is refused only when it would change what somebody calls a face in their own pictures.
#[test]
fn a_merge_asks_only_who_would_see_another_name() {
    let joined = |names: &[(&str, &str, &str)], photos: &[(&str, usize)]| {
        let t = open();
        let ids: Vec<i64> = (0..2).map(|k| t.face(&format!("k{k}"), 0.1, [1.0, k as f32, 0.0, 0.0])).collect();
        photos.iter().for_each(|(who, k)| photo(&t, &format!("{who}/{k}"), &format!("h{k}"), &format!("k{k}")));
        let (p, q) = (t.person("One", &ids[..1], &[]), t.person("Two", &ids[1..], &[]));
        t.with(|ix| ix.conn().execute("DELETE FROM person_names", []));
        for (who, one, two) in names {
            call(&t, who, p, one);
            call(&t, who, q, two);
        }
        t.with(|ix| Ok(faces::merge_told(ix, "ada", &[Who::Person(p)], Who::Person(q))?.is_some()))
    };
    let ada = [("ada", 0), ("ada", 1)];
    // The owner alone, with names from before there was a sign-in.
    assert!(joined(&[("", "Mum", "Dad"), ("ada", "Mum", "Mother")], &ada));
    let bob = [("bob", "Mum", "Dad")];
    assert!(joined(&bob, &ada), "Bob has no picture of either any more");
    assert!(joined(&bob, &[ada[0], ada[1], ("bob", 1)]), "he has only the kept one, still called Dad");
    assert!(!joined(&bob, &[ada[0], ada[1], ("bob", 0)]), "his Mum would be called Dad");
    assert!(!joined(&bob, &[ada[0], ada[1], ("bob", 0), ("bob", 1)]));
}

/// The same name twice (capitals and spaces aside) is one person: joining loses nothing.
#[tokio::test]
async fn two_people_another_account_gave_one_name_are_joined() {
    let (app, ph, ids, mum, _) = mum("others-same-name").await;
    let two = name(&app, "ada", &format!("g{}", ids.y1), "mUM").await;
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [two], "into": mum})).await;
    assert_eq!((r.status, n(&r.json, "left"), n(&r.json, "theirs")), (200, 0, 0), "{}", r.json);
    assert_eq!(of(&ph, &mum).len(), 4);
    assert!(list(&app, "ada").await.iter().any(|x| x.1 == "Mum" && x.0 == mum));
}

/// Bob merges two unnamed groups, Ada names the result, Bob undoes: her person stays whole.
#[tokio::test]
async fn undo_of_a_merge_leaves_a_person_named_since() {
    let (app, ph, ids) = setup("others-undo-merge").await;
    let (gx, gy) = (format!("g{}", ids.x1), format!("g{}", ids.y1));
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [gy], "into": gx})).await;
    let (p, m) = (r.json["person"].as_str().unwrap().to_string(), n(&r.json, "merge"));
    name(&app, "ada", &p, "Mum").await;
    let (before, hers) = (rows(&ph), list(&app, "ada").await);
    let u = post(&app, &format!("/api/photos/people/merges/{m}/undo"), "bob", json!({})).await;
    assert_eq!(u.status, 409, "{}", u.json);
    assert_eq!((rows(&ph), list(&app, "ada").await), (before, hers));

    // One of the pictures is Bob's alone: that face goes back, the others stay.
    let (app, ph, ids) = setup("others-undo-merge-part").await;
    let (gx, gy) = (format!("g{}", ids.x1), format!("g{}", ids.y1));
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [gy], "into": gx})).await;
    let (p, m) = (r.json["person"].as_str().unwrap().to_string(), n(&r.json, "merge"));
    name(&app, "ada", &p, "Mum").await;
    only_bobs(&ph, ids.z - 1);
    let u = post(&app, &format!("/api/photos/people/merges/{m}/undo"), "bob", json!({})).await;
    assert_eq!((u.status, n(&u.json, "back"), n(&u.json, "left")), (200, 2, 2), "{}", u.json);
    assert_eq!(of(&ph, &p), vec![ids.x1, ids.y1]);
}

/// A merge from before the records noted who had named whom is undone as it was then: all goes back.
#[tokio::test]
async fn undo_of_a_merge_from_before_the_update_puts_all_back() {
    let (app, ph, ids) = setup("others-undo-old-record").await;
    let (gx, gy) = (format!("g{}", ids.x1), format!("g{}", ids.y1));
    let y = of(&ph, &gy);
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [gy], "into": gx})).await;
    let m = n(&r.json, "merge");
    name(&app, "ada", r.json["person"].as_str().unwrap(), "Mum").await;
    let sql = "UPDATE merges SET kept = json_remove(kept, '$.others') WHERE id = ?1 AND json_type(kept, '$.others') = 'array'";
    assert_eq!(ph.with_db(|ix| ix.conn().execute(sql, [m])).unwrap(), 1);
    let u = post(&app, &format!("/api/photos/people/merges/{m}/undo"), "bob", json!({})).await;
    assert_eq!((u.status, n(&u.json, "left")), (200, 0), "{}", u.json);
    let with = |i: i64| ph.with_db(|ix| ix.conn().query_row("SELECT person FROM faces WHERE id = ?1", [i], |r| r.get::<_, Option<i64>>(0))).unwrap();
    assert!(y.len() == 2 && y.iter().all(|i| with(*i).is_none()));
}

/// Ada's name was there before the merge: Undo takes back what the merge brought.
#[tokio::test]
async fn undo_of_a_merge_into_a_person_already_named_works() {
    let (app, ph, ids, mum, f) = mum("others-undo-old-name").await;
    let hers = list(&app, "ada").await;
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [format!("g{}", ids.y1)], "into": mum})).await;
    let u = post(&app, &format!("/api/photos/people/merges/{}/undo", n(&r.json, "merge")), "bob", json!({})).await;
    assert_eq!((u.status, n(&u.json, "back"), n(&u.json, "left")), (200, 2, 0), "{}", u.json);
    assert_eq!((of(&ph, &mum), list(&app, "ada").await), (f, hers));
}

/// Ada's name came along with Bob's merge and she changed it since: her newest name goes back too.
#[tokio::test]
async fn undo_of_a_merge_takes_her_newest_name_back() {
    let (app, _, ids, mum, _) = mum("others-undo-rename").await;
    let theo = name(&app, "bob", &format!("g{}", ids.y1), "Theo").await;
    let r = post(&app, "/api/photos/people/merge", "bob", json!({"ids": [mum], "into": theo})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert!(list(&app, "ada").await.iter().any(|x| x.0 == theo && x.1 == "Mum"));
    name(&app, "ada", &theo, "Grandma").await;
    let u = post(&app, &format!("/api/photos/people/merges/{}/undo", n(&r.json, "merge")), "bob", json!({})).await;
    assert_eq!(u.status, 200, "{}", u.json);
    let hers = list(&app, "ada").await;
    assert!(hers.iter().any(|x| x.0 == mum && x.1 == "Grandma" && x.2 == 2), "{hers:?}");
    assert!(hers.iter().any(|x| x.0 == theo && x.1.is_empty()), "{hers:?}");
}

/// Bob moves faces to Eva, Ada then names Eva, Bob undoes: Ada's faces stay with her Eva.
#[tokio::test]
async fn undo_of_a_move_leaves_faces_with_a_person_named_since() {
    let (app, ph, ids) = setup("others-undo-move").await;
    let bo = name(&app, "bob", &format!("g{}", ids.x1), "Bo").await;
    let f = of(&ph, &bo);
    let r = post(&app, &format!("/api/photos/people/{bo}/remove"), "bob", json!({"faces": f, "move_to_name": "Eva", "send": "mv"})).await;
    let eva = r.json["moved_to"].as_str().unwrap().to_string();
    name(&app, "ada", &eva, "Aunt Eva").await;
    only_bobs(&ph, f[1]);
    let u = post(&app, "/api/photos/people/undo", "bob", json!({"sends": ["mv"]})).await;
    assert_eq!((n(&u.json, "back"), n(&u.json, "left")), (1, 1), "{}", u.json);
    assert_eq!((of(&ph, &eva), of(&ph, &bo)), (vec![f[0]], vec![f[1]]));
}

/// The answer got lost and the page sends the same press again: it is told the same numbers.
#[tokio::test]
async fn sent_again_it_says_the_same_numbers() {
    let (app, ph, _, p, f) = mum("others-again").await;
    only_bobs(&ph, f[1]);
    let pics = get_pics(&app, &p).await;
    for (act, body) in [
        ("remove", json!({"faces": f})),
        ("remove", json!({"photos": pics})),
        ("remove", json!({"faces": f, "move_to_name": "Eva"})),
        ("ignore", json!({"faces": f})),
        ("notface", json!({})),
    ] {
        let mut b = body;
        b["send"] = json!("again");
        let one = post(&app, &format!("/api/photos/people/{p}/{act}"), "bob", b.clone()).await;
        assert_eq!((n(&one.json, "changed"), n(&one.json, "left"), n(&one.json, "theirs")), (1, 1, 1), "{act}: {}", one.json);
        let state = rows(&ph);
        let two = post(&app, &format!("/api/photos/people/{p}/{act}"), "bob", b).await;
        assert_eq!((two.status, &two.json), (200, &one.json), "{act}");
        assert_eq!(rows(&ph), state, "{act}");
        assert_eq!(n(&post(&app, "/api/photos/people/undo", "bob", json!({"sends": ["again"]})).await.json, "back"), 1);
        ph.with_db(|ix| ix.conn().execute("DELETE FROM merges", [])).unwrap();
    }
    // By number, wherever they are.
    let b = json!({"faces": f, "send": "faces"});
    let one = post(&app, "/api/photos/people/faces/ignore", "bob", b.clone()).await;
    assert_eq!((n(&one.json, "changed"), n(&one.json, "left"), n(&one.json, "theirs")), (1, 1, 1), "{}", one.json);
    assert_eq!(post(&app, "/api/photos/people/faces/ignore", "bob", b).await.json, one.json);
}

async fn get_pics(app: &Shared, p: &str) -> Vec<String> {
    let v = super::http::get(app, &format!("/api/photos/people/{p}/photos"), Some("bob"), &[]).await.json;
    v["photos"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect()
}

/// Hidden faces are nobody's: bringing them back and giving them to somebody works as before.
#[tokio::test]
async fn hidden_faces_come_back_as_before() {
    let (app, ph, ids, p, f) = mum("others-hidden").await;
    let y = of(&ph, &format!("g{}", ids.y1));
    let post = |url: &str, b: Value| {
        let (app, url) = (app.clone(), format!("/api/photos/people/{url}"));
        async move { post(&app, &url, "bob", b).await }
    };
    assert_eq!(n(&post("faces/ignore", json!({"faces": y})).await.json, "changed"), 2, "nobody named them");
    assert_eq!(n(&post("marked/unignore", json!({"faces": [y[0]]})).await.json, "changed"), 1);
    assert_eq!(post("marked/assign", json!({"faces": [y[1]], "into": p})).await.status, 200);
    assert_eq!(of(&ph, &p).len(), f.len() + 1);
}

/// A photo row at `path`, of content `hash`, with the picture key `key`.
pub(super) fn photo(t: &Ix, path: &str, hash: &str, key: &str) {
    t.with(|ix| {
        ix.conn().execute(
            "INSERT OR REPLACE INTO photos(path, folder, name, size, mtime_ns, media, state, hash, thumb) VALUES (?1, 'f', ?1, 1, 1, 'image', 1, ?2, ?3)",
            params![path, hash, key],
        )
    });
}

fn call(t: &Ix, user: &str, p: i64, name: &str) {
    t.with(|ix| faces::name(ix, Who::Person(p), user, name));
}

/// Three accounts: a merge asks each of the others for itself, and a hide leaves what any of them named.
#[test]
fn three_accounts_each_keep_their_names() {
    let t = open();
    let ids: Vec<i64> = (0..4).map(|k| t.face(&format!("k{k}"), 0.1, [1.0, k as f32, 0.0, 0.0])).collect();
    for (k, who) in [(0, "ada"), (0, "bob"), (1, "bob"), (1, "cy"), (2, "bob"), (3, "bob")] {
        photo(&t, &format!("{who}/{k}"), &format!("h{k}"), &format!("k{k}"));
    }
    let (p, q) = (t.person("One", &ids[..2], &[]), t.person("Two", &ids[2..], &[]));
    t.with(|ix| ix.conn().execute("DELETE FROM person_names", []));
    call(&t, "ada", p, "One");
    call(&t, "cy", q, "Two");
    // Ada has a name for one of them, Cy for the other: nobody has two, so they can be joined.
    let r = t.with(|ix| Ok(faces::merge_many(ix, "bob", &[Who::Person(q)], Who::Person(p)).is_ok()));
    assert!(r);
    let named: Vec<(String, String)> = t.with(|ix| {
        let mut st = ix.conn().prepare("SELECT user, name FROM person_names WHERE person = ?1 ORDER BY user")?;
        st.query_map([p], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    });
    assert_eq!(named, [("ada".into(), "One".into()), ("cy".into(), "Two".into())]);
    // Face 0 is Ada's, face 1 is Cy's, the other two are in nobody else's pictures.
    let r = t.act("bob", p, "ignore", "s", &ids);
    assert_eq!(r.faces, ids[2..]);
}

/// One account does everything once; rows, records and lines are what they were before there was a
/// guard (`people_others_seen.txt` was taken from the version before it). `others` in the records is new.
#[test]
fn with_one_account_everything_is_written_as_before() {
    let t = open();
    let ids: Vec<i64> = (0..12).map(|k| t.face(&format!("k{k}"), 0.1, [1.0, 0.0, k as f32 * 0.01, 0.0])).collect();
    (0..12).for_each(|k| photo(&t, &format!("ada/{k}"), &format!("h{k}"), &format!("k{k}")));
    let (sam, bo) = (t.person("Sam", &ids[..4], &ids[4..5]), t.person("Bo", &ids[5..8], &ids[8..9]));
    call(&t, "ada", sam, "Samuel");
    t.act("ada", sam, "confirm", "c", &ids[4..5]);
    t.act("ada", sam, "remove", "r", &ids[..1]);
    t.act("ada", sam, "remove", "r", &ids[..1]);
    t.act("ada", bo, "ignore", "i", &ids[5..7]);
    t.act("ada", bo, "notface", "x", &ids[7..8]);
    t.undo("ada", "i");
    t.move_to("ada", sam, &MoveTo::Name("Eva".into()), "m", &ids[1..3]);
    let m = t.merge("ada", bo, sam);
    t.undo_record("ada", m);
    t.merge("ada", bo, sam);
    t.undo("ada", "m");
    t.batch("ada", sam, &ids[9..11], &ids[9..10]);
    t.undo("ada", "early");
    t.regroup();
    let mut names: HashMap<String, usize> = HashMap::new();
    let all: Vec<String> = t.with(|ix| {
        let mut out = Vec::new();
        for sql in [
            "SELECT json_array(id, person, auto, grp, suggest, hidden) FROM faces ORDER BY id",
            "SELECT json_array(person, user, name) FROM person_names ORDER BY person, user",
            "SELECT json_array(face, person) FROM face_not ORDER BY face, person",
            "SELECT json_array(user, person, undone, json_remove(kept, '$.mid', '$.stayed', '$.others')) FROM merges ORDER BY id",
            "SELECT json_array(k, line) FROM decision_line ORDER BY rowid",
        ] {
            let mut st = ix.conn().prepare(sql)?;
            out.extend(st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(out)
    });
    // Times are whole seconds, so which of them are equal depends on when the clock ticks: they
    // read `T` in the text, and a line must be later than the ones it replaces.
    let lines: Vec<Value> =
        all.iter().filter_map(|l| serde_json::from_str::<Value>(l).ok()?[1].as_str().and_then(|l| serde_json::from_str(l).ok())).collect();
    let at: HashMap<&str, u64> = lines.iter().map(|l| (l["id"].as_str().unwrap(), l["at"].as_u64().unwrap())).collect();
    assert_eq!(at.len(), 34);
    for l in &lines {
        for p in l["prev"].as_array().unwrap() {
            assert!(at[l["id"].as_str().unwrap()] > at[p.as_str().unwrap()], "{l}");
        }
    }
    // Random ids: numbered in the order they come up.
    let mut text = String::new();
    for w in all.join("\n").split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
        let (word, end) = w.split_at(w.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()).len());
        if [16, 32].contains(&word.len()) {
            let next = names.len();
            text += &format!("#{}", names.entry(word.to_string()).or_insert(next));
        } else if word.len() == 10 && word.parse::<u64>().is_ok() {
            text += "T";
        } else {
            text += word;
        }
        text += end;
    }
    assert_eq!(text.lines().collect::<Vec<_>>(), include_str!("people_others_seen.txt").lines().collect::<Vec<_>>());
}

const WHO: [&str; 3] = ["ada", "bob", "cy"];

/// What each account calls the person each face is with.
type View = HashMap<(usize, usize), Option<String>>;

struct Done {
    user: usize,
    send: Option<String>,
    record: i64,
    /// With whom each face was before it.
    whose: Vec<Option<i64>>,
    /// What everybody called the faces before it, who had a name for whom right after it, and whom
    /// each account has named first since.
    before: View,
    had: Vec<(usize, i64)>,
    named: Vec<(usize, i64)>,
}

fn view(t: &Ix, ids: &[i64]) -> View {
    let mut out = View::new();
    for (f, id) in ids.iter().enumerate() {
        for (u, who) in WHO.iter().enumerate() {
            let name: Option<String> = t.with(|ix| {
                use rusqlite::OptionalExtension;
                let sql = "SELECT n.name FROM faces f JOIN person_names n ON n.person = f.person WHERE f.id = ?1 AND n.user = ?2";
                ix.conn().query_row(sql, params![id, who], |r| r.get(0)).optional()
            });
            out.insert((u, f), name.map(|n| n.trim().to_lowercase()));
        }
    }
    out
}

fn has_name(t: &Ix, u: usize, p: i64) -> bool {
    t.with(|ix| ix.conn().query_row("SELECT EXISTS(SELECT 1 FROM person_names WHERE person = ?1 AND user = ?2)", params![p, WHO[u]], |r| r.get(0)))
}

/// Three accounts, each with some of the pictures, press anything in any order. After every press, for
/// everybody else and each face in one of their pictures: it is called what it was. Only two things
/// may change that: somebody who named the person takes the face out (or says it is none), and an Undo may bring back what
/// was before the press it undoes, unless that account has named the person since.
#[test]
fn whatever_the_others_press_my_names_stay() {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for seed in 0..700u64 {
        let mut r = seed.wrapping_mul(7919).wrapping_add(5);
        let t = open();
        t.with(|ix| ix.conn().execute_batch("PRAGMA synchronous = OFF"));
        let ids: Vec<i64> = (0..7).map(|k| t.face(&format!("k{k}"), 0.1, [1.0, k as f32, 0.0, 0.0])).collect();
        let mut held = [[false; 3]; 7];
        for (k, h) in held.iter_mut().enumerate() {
            for u in 0..3 {
                h[u] = !rng(&mut r).is_multiple_of(4);
                if h[u] {
                    photo(&t, &format!("{}/{k}", WHO[u]), &format!("h{k}"), &format!("k{k}"));
                }
            }
        }
        let people = [t.person("x", &ids[..3], &[]), t.person("x", &ids[3..5], &[]), t.person("x", &ids[5..7], &[])];
        t.with(|ix| ix.conn().execute("DELETE FROM person_names", []));
        // In every third story somebody named all three before it begins.
        if seed.is_multiple_of(3) {
            let who = WHO[rng(&mut r) % 3];
            people.iter().zip(["Mum", "Dad", "Eva"]).for_each(|(p, name)| call(&t, who, *p, name));
        }
        let mut all: Vec<Done> = Vec::new();
        let mut story: Vec<String> = Vec::new();
        for step in 0..16 {
            let me = rng(&mut r) % 3;
            let alive: Vec<i64> = people.iter().copied().filter(|p| t.exists(*p)).collect();
            let p = alive[rng(&mut r) % alive.len()];
            let before = view(&t, &ids);
            let whose: Vec<Option<i64>> = ids.iter().map(|i| t.state(*i).person).collect();
            let with = |id: i64| t.state(id).person;
            let here: Vec<i64> = ids.iter().copied().filter(|i| with(*i) == Some(p) && !rng(&mut r).is_multiple_of(3)).collect();
            let mut taken: Vec<i64> = Vec::new();
            let mut undoes: Option<usize> = None;
            let mut act = ["name", "name", "ignore", "notface", "remove", "move", "merge", "undo", "undo", "confirm"][rng(&mut r) % 10];
            let send = format!("s{step}");
            let mut record = None;
            match act {
                "name" => {
                    let new = !has_name(&t, me, p);
                    call(&t, WHO[me], p, ["Mum", "mum ", "Dad", "Eva"][rng(&mut r) % 4]);
                    if new {
                        all.iter_mut().filter(|d| !d.had.contains(&(me, p))).for_each(|d| d.named.push((me, p)));
                    }
                }
                "merge" => {
                    // Half the time somebody else has named as well, if there is one: chance alone seldom picks two.
                    let both = |q: i64| (0..3).any(|u| u != me && has_name(&t, u, p) && has_name(&t, u, q));
                    let pick = rng(&mut r).is_multiple_of(2);
                    let Some(q) = alive.iter().copied().filter(|q| *q != p).max_by_key(|q| pick && both(*q)) else { continue };
                    let (a, b) = if rng(&mut r).is_multiple_of(2) { (p, q) } else { (q, p) };
                    let m = t.with(|ix| Ok(faces::merge_many(ix, WHO[me], &[Who::Person(a)], Who::Person(b)).ok()));
                    match m {
                        Some(m) => record = Some((None, m.1)),
                        None => act = "merge refused",
                    }
                }
                "undo" => {
                    if all.is_empty() {
                        continue;
                    }
                    let k = rng(&mut r) % all.len();
                    let d = &all[k];
                    let ok = match &d.send {
                        Some(s) => t.undo(WHO[d.user], s).0 > 0,
                        None => matches!(t.undo_record(WHO[d.user], d.record).0, Undo::Done(_)),
                    };
                    (act, undoes) = (if ok { "undone" } else { "undo refused" }, Some(k));
                }
                _ => {
                    if here.is_empty() {
                        continue;
                    }
                    let to = alive.iter().copied().find(|q| *q != p);
                    let named = has_name(&t, me, p);
                    let got = match (act, to) {
                        ("move", Some(q)) => t.move_to(WHO[me], p, &MoveTo::Person(q), &send, &here),
                        ("move", None) => continue,
                        _ => t.act(WHO[me], p, act, &send, &here),
                    };
                    if matches!(act, "remove" | "move" | "notface") && named {
                        taken = got.faces.clone();
                    }
                    if got.faces.len() < here.len() && act != "confirm" {
                        *seen.entry("left alone").or_default() += 1;
                    }
                    record = got.record.map(|m| (Some(send), m));
                }
            }
            *seen.entry(act).or_default() += 1;
            let by = undoes.map_or(me, |k| all[k].user);
            story.push(format!("{step}: {} {act} {p} {here:?} (undoes {undoes:?})", WHO[by]));
            let now = view(&t, &ids);
            for (&(u, f), was) in before.iter().filter(|(k, was)| k.0 != by && held[k.1][k.0] && was.is_some()) {
                let is = &now[&(u, f)];
                if is == was || taken.contains(&ids[f]) {
                    continue;
                }
                // Back to what it was called then, or with whom it was then, by the name this account calls them now.
                let back = undoes.is_some_and(|k| all[k].before[&(u, f)] == *is || all[k].whose[f] == with(ids[f]));
                assert!(back, "seed {seed}: {} called face {} {was:?}, now {is:?} {story:?}", WHO[u], ids[f]);
            }
            // Named since: not even an Undo takes it.
            for (u, q) in undoes.iter().flat_map(|k| &all[*k].named).filter(|n| n.0 != by) {
                for f in (0..ids.len()).filter(|f| held[*f][*u] && whose[*f] == Some(*q)) {
                    assert_eq!(now[&(*u, f)], before[&(*u, f)], "seed {seed}: {} named face {} since {story:?}", WHO[*u], ids[f]);
                    *seen.entry("named since").or_default() += 1;
                }
            }
            if let Some((send, record)) = record {
                let had = (0..3).flat_map(|u| people.map(|q| (u, q))).filter(|(u, q)| has_name(&t, *u, *q)).collect();
                all.push(Done { user: me, send, record, before, whose, had, named: Vec::new() });
            }
        }
    }
    for what in ["name", "ignore", "notface", "remove", "move", "merge", "merge refused", "undone", "undo refused", "left alone", "named since"] {
        assert!(seen.get(what).is_some_and(|n| *n > 100), "{what} happened too seldom to prove anything: {seen:?}");
    }
}

fn stamp(store: &crate::store::Store, p: &str) -> std::time::SystemTime {
    std::fs::metadata(store.full(p)).unwrap().modified().unwrap()
}

/// `from` copied to `to` with the same size and time, as a program that keeps the time does it.
fn copy_with_time(store: &crate::store::Store, from: &str, to: &str) {
    std::fs::create_dir_all(store.full(to).parent().unwrap()).unwrap();
    std::fs::copy(store.full(from), store.full(to)).unwrap();
    std::fs::File::options().write(true).open(store.full(to)).unwrap().set_modified(stamp(store, from)).unwrap();
}

/// The scan's "gone here, new there, same size and time: moved" is about one account's files.
#[test]
fn a_copy_in_another_account_is_no_move() {
    let (store, svc) = super::with_pictures();
    super::hold_index_lag(&store.root);
    std::fs::create_dir_all(store.full("bob/Pics")).unwrap();
    std::fs::create_dir_all(store.full("ann/Trip/Moved")).unwrap();
    svc.enable("ann/Trip", "ann").unwrap();
    svc.enable("bob/Pics", "bob").unwrap();
    super::rescan(&svc);
    super::testkit::settle(&svc);
    let id = |p: &str| -> Option<i64> {
        use rusqlite::OptionalExtension;
        svc.with_db(|ix| ix.conn().query_row("SELECT id FROM photos WHERE path = ?1", [p], |r| r.get(0)).optional()).unwrap()
    };
    let (beach, sunset) = (id("ann/Trip/beach.jpg").unwrap(), id("ann/Trip/sunset.JPG").unwrap());
    // Ann's beach is gone when Bob's copy of it is first seen; her sunset really moves.
    copy_with_time(&store, "ann/Trip/beach.jpg", "bob/Pics/beach.jpg");
    std::fs::remove_file(store.full("ann/Trip/beach.jpg")).unwrap();
    copy_with_time(&store, "ann/Trip/sunset.JPG", "bob/Pics/sunset.JPG");
    std::fs::rename(store.full("ann/Trip/sunset.JPG"), store.full("ann/Trip/Moved/sunset.JPG")).unwrap();
    super::rescan(&svc);
    super::testkit::settle(&svc);
    assert_eq!(id("ann/Trip/beach.jpg"), None);
    assert!(id("bob/Pics/beach.jpg").is_some_and(|i| i != beach), "Bob's own row, not Ann's");
    assert_eq!(id("ann/Trip/Moved/sunset.JPG"), Some(sunset), "Ann's move is hers, whatever Bob copied");
    assert!(id("bob/Pics/sunset.JPG").is_some_and(|i| i != sunset));
    svc.stop();
}

/// Without separate spaces a top folder is only a folder: a move between two keeps the row.
#[test]
fn without_spaces_a_move_between_top_folders_is_a_move() {
    let root = super::tmp("others-no-spaces");
    let store = crate::store::Store { root, keep: 3, spaces: false };
    for d in ["one", "two"] {
        std::fs::create_dir_all(store.full(d)).unwrap();
    }
    std::fs::write(store.full("one/a.jpg"), super::jpeg(&super::halves(60, 40))).unwrap();
    let svc = Photos::start(&store, super::config(1, false)).unwrap();
    super::hold_index_lag(&store.root);
    svc.enable("one", "ann").unwrap();
    svc.enable("two", "ann").unwrap();
    super::rescan(&svc);
    super::testkit::settle(&svc);
    let id = |p: &str| -> i64 { svc.with_db(|ix| ix.conn().query_row("SELECT id FROM photos WHERE path = ?1", [p], |r| r.get(0))).unwrap() };
    let was = id("one/a.jpg");
    std::fs::rename(store.full("one/a.jpg"), store.full("two/a.jpg")).unwrap();
    super::rescan(&svc);
    super::testkit::settle(&svc);
    assert_eq!(id("two/a.jpg"), was);
    svc.stop();
}

/// Asked for every face of a press, so never by walking a table.
#[test]
fn whose_a_face_is_is_looked_up_by_index() {
    let t = open();
    let plan: Vec<String> = t.with(|ix| {
        let mut st = ix.conn().prepare(&format!("EXPLAIN QUERY PLAN {}", super::super::others::WHOSE))?;
        st.query_map(params![1, "ada"], |r| r.get(3))?.collect()
    });
    assert!(plan.iter().filter(|l| l.contains("photos_thumb_key") || l.contains("photos_hash")).count() == 2, "{plan:?}");
    assert!(!plan.iter().any(|l| l.contains("SCAN f") || l.contains("SCAN n") || l.contains("SCAN p")), "{plan:?}");
}

/// The faces of the picture at `key` as the scan finds them: Ann-like, and somebody else beside her.
fn scan(t: &Ix, key: &str, who: &[[f32; 4]]) {
    let found: Vec<Found> = who
        .iter()
        .enumerate()
        .map(|(i, e)| Found { x: 0.1 + 0.4 * i as f32, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: e.to_vec() })
        .collect();
    t.with(|ix| faces::keep(ix, key, M, &found));
}

/// (person, given by hand, mark) of each face at `key`.
fn at(t: &Ix, key: &str) -> Vec<(Option<i64>, bool, i64)> {
    t.with(|ix| {
        let mut st = ix.conn().prepare("SELECT person, auto = 0, hidden FROM faces WHERE thumb = ?1 ORDER BY x")?;
        st.query_map([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
    })
}

const MUM: [f32; 4] = [1.0, 0.0, 0.0, 0.0];
const SISTER: [f32; 4] = [0.9, 0.3, 0.0, 0.0];

/// A picture of two that Ada and Bob both have, unedited; Mum is a person both of them named.
fn both_have_it() -> (Ix, i64) {
    let t = open();
    for who in ["ada", "bob"] {
        photo(&t, &format!("{who}/1"), "h", "h");
    }
    scan(&t, "h", &[MUM, SISTER]);
    let first: i64 = t.with(|ix| ix.conn().query_row("SELECT MIN(id) FROM faces", [], |r| r.get(0)));
    let p = t.person("", &[first], &[]);
    call(&t, "ada", p, "Mum");
    call(&t, "bob", p, "Ann");
    (t, p)
}

/// One of them turns the picture, whichever: it is still Mum in both, and nobody took her from the other.
#[test]
fn a_turn_keeps_the_names_of_both() {
    for who in ["ada", "bob"] {
        let (t, p) = both_have_it();
        let before = at(&t, "h");
        photo(&t, &format!("{who}/1"), "h", "h|turned");
        scan(&t, "h|turned", &[MUM, SISTER]);
        assert_eq!(at(&t, "h"), before, "{who} turned it: the other one's is as it was");
        assert_eq!(at(&t, "h|turned"), [(Some(p), true, 0), (None, true, 0)], "{who} turned it, and Mum's sister is not Mum");
        let lines: i64 = t.with(|ix| {
            ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE k LIKE 'face:%|h|turned|%' AND line LIKE '%sid%'", [], |r| r.get(0))
        });
        let alias: i64 = t.with(|ix| ix.conn().query_row("SELECT COUNT(*) FROM decision_line WHERE k LIKE 'alias:%'", [], |r| r.get(0)));
        assert_eq!((lines, alias), (1, 0), "a line of its own, and none that leads the other's away");
        // The other one turns it too: their faces come along as ever.
        let other = if who == "ada" { "bob" } else { "ada" };
        photo(&t, &format!("{other}/1"), "h", "h|other");
        scan(&t, "h|other", &[MUM, SISTER]);
        assert_eq!(at(&t, "h|other"), [(Some(p), true, 0), (None, true, 0)]);
    }
}

/// What came with the copy: a Yes, "not Sam", hidden; a guess stays a guess.
#[test]
fn a_turn_takes_marks_and_answers_along() {
    let (t, p) = both_have_it();
    let ids: Vec<i64> = t.with(|ix| ix.conn().prepare("SELECT id FROM faces ORDER BY x")?.query_map([], |r| r.get(0))?.collect());
    t.with(|ix| {
        faces::confirmed_table(ix.conn())?;
        ix.conn().execute("UPDATE faces SET auto = 1 WHERE id = ?1", [ids[0]])?;
        ix.conn().execute("INSERT INTO face_confirmed(face, person) VALUES(?1, ?2)", [ids[0], p])?;
        ix.conn().execute("INSERT INTO face_not(face, person) VALUES(?1, ?2)", [ids[1], p])?;
        ix.conn().execute("UPDATE faces SET hidden = 3 WHERE id = ?1", [ids[1]])
    });
    photo(&t, "ada/1", "h", "h|turned");
    scan(&t, "h|turned", &[MUM, SISTER]);
    assert_eq!(at(&t, "h|turned"), [(Some(p), false, 0), (None, true, 3)]);
    let count = |sql: &str| t.with(|ix| ix.conn().query_row(sql, [p], |r| r.get::<_, i64>(0)));
    assert_eq!(count("SELECT COUNT(*) FROM face_confirmed WHERE person = ?1"), 2);
    assert_eq!(count("SELECT COUNT(*) FROM face_not WHERE person = ?1"), 2);
}

/// Ada turned it and said that isn't Mum; she turns it once more: Bob's untouched copy doesn't bring Mum back.
#[test]
fn what_was_decided_about_the_turned_picture_goes_first() {
    let (t, p) = both_have_it();
    photo(&t, "ada/1", "h", "h|90");
    scan(&t, "h|90", &[MUM, SISTER]);
    let hers: i64 = t.with(|ix| ix.conn().query_row("SELECT id FROM faces WHERE thumb = 'h|90' AND person = ?1", [p], |r| r.get(0)));
    assert_eq!(t.act("ada", p, "remove", "s", &[hers]).faces, [hers]);
    photo(&t, "ada/1", "h", "h|180");
    scan(&t, "h|180", &[MUM, SISTER]);
    assert_eq!(at(&t, "h|180")[0].0, None);
    assert_eq!(at(&t, "h")[0].0, Some(p), "Bob's");
}

/// One account with two copies, a shared drive, or no accounts at all: as before, the new key's faces
/// are new. Bob's name is elsewhere.
#[test]
fn without_another_account_at_the_old_key_nothing_is_copied() {
    for (one, two, user) in [("ada/1", "ada/2", "bob"), ("ada/1", "+all/2", "bob"), ("+all/1", "ada/2", "bob"), ("Pics/1", "Old/2", "")] {
        let t = open();
        photo(&t, one, "h", "h");
        photo(&t, two, "h", "h");
        scan(&t, "h", &[MUM]);
        let id: i64 = t.with(|ix| ix.conn().query_row("SELECT id FROM faces", [], |r| r.get(0)));
        let p = t.person("", &[id], &[]);
        t.with(|ix| ix.conn().execute("DELETE FROM person_names", []));
        call(&t, user, p, "Mum");
        photo(&t, one, "h", "h|turned");
        scan(&t, "h|turned", &[MUM]);
        assert_eq!((at(&t, "h"), at(&t, "h|turned")), (vec![(Some(p), true, 0)], vec![(None, true, 0)]), "{one} {two}");
    }
}

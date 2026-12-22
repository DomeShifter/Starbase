//! Settings > Photos "Delete all face data / AI tags" (card 147) through the router: a user
//! deletes only their own library's data, "for everyone" is the owner's alone and turns the
//! feature off.

use super::http::{Got, get, send};
use super::*;
use crate::photos::{faces, tags};
use crate::{Shared, auth};

async fn post(app: &Shared, uri: &str, who: Option<&str>, body: Value) -> Got {
    send(app, "POST", uri, who, &[], &body.to_string()).await
}

fn count(ph: &Photos, sql: &str, thumb: &str) -> i64 {
    ph.with_db(|ix| ix.conn().query_row(sql, [thumb], |r| r.get(0))).unwrap()
}

#[tokio::test]
async fn delete_face_data_and_ai_tags_mine_and_everyone() {
    let root = tmp("forget");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, img) in [("ada/Pics/a.jpg", halves(60, 40)), ("bob/Mine/b.jpg", halves(40, 60))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&img)).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for (u, f) in [("ada", "ada/Pics"), ("bob", "bob/Mine")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await.status, 200);
    }
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < 2 {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let paths = ph.with_db(faces::thumb_paths).unwrap();
    let key = |u: &str| paths.iter().find(|(_, p)| p.starts_with(&format!("{u}/"))).unwrap().0.clone();
    let (ta, tb) = (key("ada"), key("bob"));
    assert_ne!(ta, tb);

    // Faces, a name each, tags and fingerprints for both pictures; both features on.
    let fmodel = ph.face_model().to_string();
    let tmodel = ph.tags_model();
    let emb: Vec<f32> = (0..tags::FINGERPRINT_LEN).map(|i| i as f32 / 1000.0).collect();
    let found = |x: f32| faces::Found { x, y: 0.1, w: 0.2, h: 0.2, score: 0.95, px: 80.0, emb: vec![1.0, x, 0.0, 0.0] };
    ph.with_db(|ix| -> rusqlite::Result<()> {
        faces::set_setting(ix, "faces", "on")?;
        tags::set_on(ix, true)?;
        for (thumb, user) in [(&ta, "ada"), (&tb, "bob")] {
            faces::keep(ix, thumb, &fmodel, &[found(0.1), found(0.5)])?;
            let c = ix.conn();
            c.execute("INSERT INTO people(name, created) VALUES('', 0)", [])?;
            let p = c.last_insert_rowid();
            c.execute("UPDATE faces SET person = ?1 WHERE thumb = ?2", rusqlite::params![p, thumb])?;
            c.execute("INSERT INTO person_names(person, user, name) VALUES(?1, ?2, 'Mum')", rusqlite::params![p, user])?;
            let f: i64 = c.query_row("SELECT id FROM faces WHERE thumb = ?1 LIMIT 1", [thumb], |r| r.get(0))?;
            c.execute("INSERT INTO face_not(face, person) VALUES(?1, 999)", [f])?;
            tags::keep(ix, thumb, tmodel, &emb, &[("dog".to_string(), 0.3), ("beach".to_string(), 0.2)])?;
        }
        Ok(())
    })
    .unwrap();
    let faces_of = |t: &str| count(&ph, "SELECT COUNT(*) FROM faces WHERE thumb = ?1", t);
    let tags_of = |t: &str| count(&ph, "SELECT COUNT(*) FROM ai_tags WHERE thumb = ?1", t);
    let names_of = |u: &str| count(&ph, "SELECT COUNT(*) FROM person_names WHERE user = ?1", u);
    assert_eq!((faces_of(&ta), faces_of(&tb), tags_of(&ta), tags_of(&tb)), (2, 2, 2, 2));

    // Nobody signed in: refused. Not the owner: never "for everyone".
    for uri in ["/api/photos/faces/delete", "/api/photos/tags/delete"] {
        assert_eq!(post(&app, uri, None, json!({})).await.status, 401, "{uri}");
        assert_eq!(post(&app, uri, Some("ada"), json!({"everyone": true})).await.status, 403, "{uri}");
    }
    assert_eq!((faces_of(&ta), faces_of(&tb), tags_of(&ta), tags_of(&tb)), (2, 2, 2, 2), "a refusal deletes nothing");

    // Card 424: the button on Ada's page while Bob is signed in on that browser: his data stays.
    for uri in ["/api/photos/faces/delete", "/api/photos/tags/delete"] {
        let g =
            send(&app, "POST", uri, Some("bob"), &[(axum::http::HeaderName::from_static(starbase_design::page_person::HEADER), "ada")], "{}").await;
        assert_eq!((g.status, &g.json["other_person"]), (starbase_design::page_person::STATUS, &json!(true)), "{uri}: {}", g.json);
    }
    assert_eq!((faces_of(&ta), faces_of(&tb), tags_of(&ta), tags_of(&tb)), (2, 2, 2, 2), "refused on another person's page");
    assert_eq!((names_of("ada"), names_of("bob")), (1, 1));

    // Ada, her own library: her faces, names and "not this person" go; Bob's stay.
    let r = post(&app, "/api/photos/faces/delete", Some("ada"), json!({})).await;
    assert_eq!((r.status, &r.json["deleted"]), (200, &json!(2)), "{}", r.json);
    assert_eq!((faces_of(&ta), faces_of(&tb)), (0, 2));
    assert_eq!((names_of("ada"), names_of("bob")), (0, 1));
    assert_eq!(count(&ph, "SELECT COUNT(*) FROM face_not WHERE ?1 = ?1", ""), 1, "only Bob's answer is left");
    assert_eq!(count(&ph, "SELECT COUNT(*) FROM people WHERE ?1 = ?1", ""), 1, "Ada's person is gone");
    assert_eq!(count(&ph, "SELECT COUNT(*) FROM faces_done WHERE thumb = ?1", &ta), 1, "marked looked-at: not rebuilt");
    assert!(ph.faces_on(), "her delete leaves the server's switch alone");

    // Ada's AI tags: hers go (not to be redone), Bob's stay; labels she types are elsewhere.
    let r = post(&app, "/api/photos/tags/delete", Some("ada"), json!({})).await;
    assert_eq!((r.status, &r.json["deleted"]), (200, &json!(2)), "{}", r.json);
    assert_eq!((tags_of(&ta), tags_of(&tb)), (0, 2));
    assert_eq!(count(&ph, "SELECT COUNT(*) FROM ai_fingerprints WHERE thumb = ?1", &ta), 0);
    assert_eq!(count(&ph, "SELECT COUNT(*) FROM ai_tags_done WHERE thumb = ?1", &ta), 1);
    assert!(ph.tags_on());

    // The owner, for everyone: all of it, and both features off.
    let r = post(&app, "/api/photos/faces/delete", Some("boss"), json!({"everyone": true})).await;
    assert_eq!((r.status, &r.json["deleted"]), (200, &json!(2)), "{}", r.json);
    for table in ["faces", "faces_done", "people", "person_names", "face_not"] {
        assert_eq!(count(&ph, &format!("SELECT COUNT(*) FROM {table} WHERE ?1 = ?1"), ""), 0, "{table}");
    }
    assert!(!ph.faces_on());
    assert_eq!(get(&app, "/api/photos/faces", Some("ada"), &[]).await.json["on"], json!(false));
    let r = post(&app, "/api/photos/tags/delete", Some("boss"), json!({"everyone": true})).await;
    assert_eq!((r.status, &r.json["deleted"]), (200, &json!(2)), "{}", r.json);
    for table in ["ai_tags", "ai_tags_done", "ai_fingerprints"] {
        assert_eq!(count(&ph, &format!("SELECT COUNT(*) FROM {table} WHERE ?1 = ?1"), ""), 0, "{table}");
    }
    assert_eq!(get(&app, "/api/photos/tags", Some("ada"), &[]).await.json["on"], json!(false));
    // The photos themselves are untouched.
    assert_eq!(ph.with_db(faces::thumb_paths).unwrap().len(), 2);
}

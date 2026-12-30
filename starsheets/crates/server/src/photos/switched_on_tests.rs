//! A folder that Photos is switched on for shows its pictures in All photos at the next question,
//! also when All photos was asked (and its empty list kept) before.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

/// Three accounts; pictures lie in ann/Trip and bob/Own, and Photos is on nowhere.
fn new_server(what: &str) -> Shared {
    let s = Store { root: tmp(what), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for p in ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "bob/Own/his.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b"x").unwrap();
    }
    s.synced_index().unwrap();
    s.synced_folders().unwrap();
    Arc::new(crate::App::for_test(s).build())
}

fn ok(r: Got) {
    assert!(r.status < 300, "{} {}", r.status, r.json);
}

/// The names in `who`'s All photos, asked once.
async fn all(app: &Shared, who: &str) -> Vec<String> {
    let g = get(app, "/api/photos?all=1", Some(who), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let mut names: Vec<String> = g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    names.sort();
    names
}

async fn upload(app: &Shared, folder: &str, name: &str) {
    ok(send(app, "POST", &format!("/api/files?folder={folder}&name={name}&as_is=1&skip_dup=1"), Some("ann"), &[], name).await);
}

async fn scan(svc: &Arc<Photos>) {
    let s2 = svc.clone();
    tokio::task::spawn_blocking(move || s2.full_scan()).await.unwrap();
    testkit::settle_async(svc).await;
}

#[tokio::test]
async fn a_folder_switched_on_shows_in_all_photos_at_the_next_question() {
    let app = new_server("switched-on");
    for who in ["ann", "bob"] {
        assert!(all(&app, who).await.is_empty(), "Photos is on nowhere yet");
    }
    let svc = service(&app.store).unwrap();
    for round in 0..2 {
        ok(send(&app, "POST", "/api/photos/enable?folder=ann%2FTrip", Some("ann"), &[], "").await);
        testkit::settle_async(&svc).await;
        assert_eq!(all(&app, "ann").await, ["a.jpg", "b.jpg"], "switched on, round {round}");
        assert!(all(&app, "bob").await.is_empty(), "ann's folder is not bob's, and his own is off");
        let built = library::builds(&svc, "ann");
        for _ in 0..3 {
            // Switched on already: nothing changes, so nothing is read anew.
            ok(send(&app, "POST", "/api/photos/enable?folder=ann%2FTrip", Some("ann"), &[], "").await);
            testkit::settle_async(&svc).await;
            assert_eq!(all(&app, "ann").await.len(), 2);
        }
        assert_eq!(library::builds(&svc, "ann"), built, "the kept list answers ({})", library::build_why(&svc, "ann"));
        ok(send(&app, "POST", "/api/photos/disable?folder=ann%2FTrip", Some("ann"), &[], "").await);
        assert!(all(&app, "ann").await.is_empty(), "switched off: gone at the next question, round {round}");
    }
}

/// Photos > All photos (empty) > Upload, the page asking in between, and My files never opened.
#[tokio::test]
async fn the_first_pictures_uploaded_show_in_all_photos() {
    let app = new_server("first-upload");
    assert!(all(&app, "ann").await.is_empty(), "Photos is on nowhere yet");
    let svc = service(&app.store).unwrap();
    for name in ["n1.jpg", "n2.jpg", "n3.jpg"] {
        upload(&app, "", name).await;
        let _ = all(&app, "ann").await;
    }
    assert!(svc.covers_own("ann"), "uploading a picture to My files switches it on, as opening it does");
    scan(&svc).await;
    assert_eq!(all(&app, "ann").await, ["a.jpg", "b.jpg", "n1.jpg", "n2.jpg", "n3.jpg"]);
    // And later ones, into a folder that has been on for a while.
    for name in ["n4.jpg", "n5.jpg"] {
        upload(&app, "ann%2FTrip", name).await;
        scan(&svc).await;
        assert!(all(&app, "ann").await.contains(&name.to_string()), "{name} is missing ({})", library::build_why(&svc, "ann"));
    }
    assert!(all(&app, "bob").await.is_empty(), "nothing of ann's reaches bob");
}

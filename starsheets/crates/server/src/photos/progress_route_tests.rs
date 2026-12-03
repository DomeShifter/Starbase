//! `GET api/photos/background` through the router: each person sees only their own counts.

use super::http::{get, send};
use super::*;
use crate::{Shared, auth};

#[tokio::test]
async fn each_person_sees_only_their_own_pictures_counted() {
    let root = tmp("background");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for p in ["ada/Pics/a.jpg", "ada/Pics/b.jpg", "bob/Mine/c.jpg"] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        let img = match p {
            "ada/Pics/a.jpg" => halves(60, 40),
            "ada/Pics/b.jpg" => halves(40, 60),
            _ => halves(50, 50),
        };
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
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < 3 {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    ph.with_db(|ix| faces::set_setting(ix, "faces", "on")).unwrap();
    assert_eq!(get(&app, "/api/photos/background", None, &[]).await.status, 401);
    // The faces models are absent in tests, so the line reads as AI tags or nothing; what matters
    // is that the totals are each person's own, never the server's.
    let (ada, bob) = {
        let me = |n: &str| auth::users(&app.store).into_iter().find(|u| u.username == n);
        (ph.background(&app, &me("ada")), ph.background(&app, &me("bob")))
    };
    assert_eq!((ada["total"].as_u64(), bob["total"].as_u64()), (Some(2), Some(1)), "{ada} {bob}");
    let via_route = get(&app, "/api/photos/background", Some("bob"), &[]).await.json;
    assert_eq!(via_route["total"], 1);
}

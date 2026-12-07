//! Card 193 slice 2: `POST /api/photos/have` answers only from my own pictures.

use super::http::send;
use super::*;
use crate::{Shared, auth, sharing};
use serde_json::json;
use sha2::{Digest, Sha256};

fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

async fn ask(app: &Shared, who: &str, list: &[(&str, usize)]) -> (u16, Value) {
    let body: Vec<Value> = list.iter().map(|(h, s)| json!({"sha256": h, "size": s})).collect();
    let g = send(app, "POST", "/api/photos/have", Some(who), &[], &json!(body).to_string()).await;
    (g.status, g.json)
}

#[tokio::test]
async fn only_my_own_pictures_are_reported() {
    let root = tmp("have");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob"), ("cat", "Cat"), ("dan", "Dan")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let (p1, p2, p3, p4) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)), jpeg(&halves(50, 30)), jpeg(&halves(30, 50)));
    let files = [
        ("ann/Holidays/2024/a.jpg", &p1),
        ("ann/Other/b.jpg", &p2),
        ("ann/Shared/s.jpg", &p4),
        ("bob/Pics/x.jpg", &p1),
        ("bob/Pics/solo.jpg", &p3),
        ("ann/.bin/gone.jpg", &p3),
    ];
    for (p, b) in files {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), b).unwrap();
    }
    std::fs::create_dir_all(s.full("dan")).unwrap();
    let _ = s.synced_index().unwrap();
    let folder = |p: &str| s.synced_folders().unwrap().iter().find(|(_, f)| *f == p).unwrap().0.clone();
    let shared = folder("ann/Shared");
    sharing::update(&s, sharing::Item::Folder(&shared), "ann/Shared", &json!({"people": {"cat": "view"}}), sharing::Role::Owner).unwrap();
    let app = super::dups_tests::app_of(root, s);
    for (u, f) in [("ann", "ann"), ("bob", "bob")] {
        let e = send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await;
        assert_eq!(e.status, 200, "{u}: {}", e.json);
    }
    let svc = service(&app.store).unwrap();
    for p in ["ann/Holidays/2024/a.jpg", "ann/Other/b.jpg", "ann/Shared/s.jpg", "bob/Pics/x.jpg", "bob/Pics/solo.jpg"] {
        let t = Instant::now();
        while svc.row(p).is_none_or(|r| r.state != State::Ready) {
            assert!(t.elapsed() < Duration::from_secs(60), "{p} never read");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let (h1, h2, h3, h4) = (sha(&p1), sha(&p2), sha(&p3), sha(&p4));
    let nobody = sha(b"nobody has this");

    // Own duplicate found, with its place; a hash nobody holds is not reported.
    let (st, a) = ask(&app, "ann", &[(&h1, p1.len()), (&h2, p2.len()), (&nobody, 5)]).await;
    assert_eq!(st, 200, "{a}");
    let have = a["have"].as_array().unwrap();
    assert_eq!(have.len(), 2, "{a}");
    let one = have.iter().find(|x| x["sha256"] == h1.as_str()).unwrap();
    assert_eq!((one["name"].clone(), one["folder"].clone()), (json!("a.jpg"), json!("Holidays/2024")), "{a}");
    // A file only in my bin (or a hidden folder) is not "already there".
    // Same hash, wrong size: not a match.
    let (_, w) = ask(&app, "ann", &[(&h1, p1.len() + 1)]).await;
    assert_eq!(w["have"], json!([]), "{w}");

    // Bob holds the same bytes as Ann: he sees his own place only, never hers.
    let (_, b) = ask(&app, "bob", &[(&h1, p1.len())]).await;
    assert_eq!(b["have"][0]["folder"], "Pics", "{b}");
    assert!(!b.to_string().contains("ann") && !b.to_string().contains("Holidays"), "{b}");

    // Someone else's picture answers exactly like a hash nobody holds (Cat asks for Bob's solo
    // picture and for Ann's shared one: shared with her is not hers).
    let (s1, other) = ask(&app, "cat", &[(&h3, p3.len()), (&h4, p4.len())]).await;
    let (s2, unknown) = ask(&app, "cat", &[(&nobody, p3.len()), (&sha(b"another"), p4.len())]).await;
    assert_eq!((s1, s2), (200, 200));
    assert_eq!(other, unknown, "{other}");
    assert_eq!(other, json!({"have": []}));
    // Bin only: Ann's binned copy of Bob's solo picture does not count, and Ann does not hold it.
    let (_, bin) = ask(&app, "ann", &[(&h3, p3.len())]).await;
    assert_eq!(bin, json!({"have": []}), "{bin}");

    // An empty library, and an empty question.
    let (st, d) = ask(&app, "dan", &[(&h1, p1.len())]).await;
    assert_eq!((st, d), (200, json!({"have": []})));
    assert_eq!(ask(&app, "ann", &[]).await, (200, json!({"have": []})));

    // Bounded: 1000 is fine, 1001 is refused; bad input is refused or ignored; not signed in is 401.
    let many: Vec<(String, usize)> = (0..super::have::MAX_ASKED).map(|i| (sha(i.to_string().as_bytes()), 1)).collect();
    let many_ref: Vec<(&str, usize)> = many.iter().map(|(h, s)| (h.as_str(), *s)).collect();
    assert_eq!(ask(&app, "ann", &many_ref).await.0, 200);
    let mut over = many_ref.clone();
    over.push((&nobody, 1));
    assert_eq!(ask(&app, "ann", &over).await.0, 413);
    assert_eq!(send(&app, "POST", "/api/photos/have", Some("ann"), &[], "{\"x\":1}").await.status, 400);
    assert_eq!(ask(&app, "ann", &[("zz", 1)]).await.1, json!({"have": []}));
    assert_eq!(send(&app, "POST", "/api/photos/have", None, &[], "[]").await.status, 401);
    assert_eq!(send(&app, "GET", "/api/photos/have", Some("ann"), &[], "").await.status, 405);
}

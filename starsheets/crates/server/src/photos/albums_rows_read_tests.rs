//! Card 364 slice 4a: the Albums, Places and Events pages read only the index rows of the
//! pictures they show, never the whole library. A fake library of 2,000 pictures (ann's) plus
//! one of bob's: bob's pages, and ann's 3-picture album, read a handful of rows, not 2,001.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth};

const N: usize = 2000;

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// `N` one-byte pictures in ann/Big (read as broken, still listed) and one real one in
/// bob/Pics, both folders turned on, waited on until both lists are complete and nothing waits.
async fn library() -> (Shared, HashMap<String, String>) {
    library_and(&[]).await
}

/// [`library`] with `more` files in bob/Pics.
async fn library_and(more: &[(String, Vec<u8>)]) -> (Shared, HashMap<String, String>) {
    let root = tmp("albums-rows-read");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, name) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, name, &format!("{u}password")).unwrap();
    }
    std::fs::create_dir_all(s.full("ann/Big")).unwrap();
    for i in 0..N {
        std::fs::write(s.full(&format!("ann/Big/p{i}.jpg")), b"x").unwrap();
    }
    std::fs::create_dir_all(s.full("bob/Pics")).unwrap();
    std::fs::write(s.full("bob/Pics/b.jpg"), jpeg(&halves(30, 20))).unwrap();
    for (name, bytes) in more {
        std::fs::write(s.full(&format!("bob/Pics/{name}")), bytes).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for (who, folder) in [("bob", "bob/Pics"), ("ann", "ann/Big")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={folder}"), Some(who), &[], "").await.status, 200);
    }
    let t = Instant::now();
    for (who, n) in [("ann", N), ("bob", 1 + more.len())] {
        loop {
            let g = get(&app, "/api/photos?all=1", Some(who), &[]).await;
            assert_eq!(g.status, 200, "{}", g.json);
            if g.json["photos"].as_array().map(Vec::len) == Some(n) && g.json["waiting"] == 0 {
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(120), "{who}: not listed: {}", g.json["photos"].as_array().map_or(0, Vec::len));
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    (app, ids)
}

/// The rows one GET reads (status 200 asserted), and its answer.
async fn read_by(app: &Shared, uri: &str, who: &str) -> (usize, Value) {
    let before = rows_read(&app.store.root);
    let g = get(app, uri, Some(who), &[]).await;
    assert_eq!(g.status, 200, "{uri}: {}", g.json);
    (rows_read(&app.store.root) - before, g.json)
}

#[tokio::test(flavor = "multi_thread")]
async fn album_place_and_event_pages_read_only_the_shown_pictures() {
    // Not in parallel with the store-lock timing test or the big kept-list tests.
    let _turn = library::TIMED_TURN.lock().await;
    let (app, ids) = library().await;
    let ann3: Vec<&String> = (0..3).map(|i| &ids[&format!("ann/Big/p{i}.jpg")]).collect();
    let g = post(&app, "/api/photos/albums", "ann", json!({"name": "Three", "files": ann3})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let ann_album = g.json["id"].as_str().unwrap().to_string();
    let g = post(&app, "/api/photos/albums", "bob", json!({"name": "Mine", "files": [&ids["bob/Pics/b.jpg"]]})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let bob_album = g.json["id"].as_str().unwrap().to_string();

    // Positive control: the counter sees a whole-library read when one happens.
    let before = rows_read(&app.store.root);
    let all = service(&app.store).unwrap().all_rows();
    assert_eq!(all.len(), N + 1);
    assert_eq!(rows_read(&app.store.root) - before, N + 1, "the counter counts a whole-index read");

    // Same answers as ever, but the rows read follow the pictures shown, not the library.
    let (n, j) = read_by(&app, "/api/photos/albums", "ann").await;
    assert_eq!(j["albums"][0]["count"], 3, "{j}");
    assert!(n <= 3, "ann's album list read {n} rows for a 3-picture album");
    let (n, j) = read_by(&app, &format!("/api/photos/albums/{ann_album}"), "ann").await;
    assert_eq!(j["photos"].as_array().map(Vec::len), Some(3), "{j}");
    assert!(n <= 3, "ann's album read {n} rows for 3 pictures");
    let (n, j) = read_by(&app, "/api/photos/albums", "bob").await;
    assert_eq!(j["albums"][0]["count"], 1, "{j}");
    assert!(n <= 1, "bob's album list read {n} rows for 1 picture");
    let (n, j) = read_by(&app, &format!("/api/photos/albums/{bob_album}"), "bob").await;
    assert_eq!(j["photos"].as_array().map(Vec::len), Some(1), "{j}");
    assert!(n <= 1, "bob's album read {n} rows for 1 picture");
    for uri in ["/api/photos/places", "/api/photos/places?all=1", "/api/photos/events"] {
        let (n, _) = read_by(&app, uri, "bob").await;
        assert!(n <= 1, "{uri}: bob's page read {n} rows; he has 1 picture in a library of {}", N + 1);
    }
}

/// The card says what the album's page shows: every picture counts, and the cover is the newest that has a preview,
/// however many newer ones could not be read.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_s_cover_is_the_newest_picture_with_a_preview() {
    let _turn = library::TIMED_TURN.lock().await;
    let dated = with_exif(&jpeg(&halves(30, 20)), &exif_block(1, "2024:01:01 10:00:00", None));
    let mut more = vec![("old.jpg".to_string(), jpeg(&halves(31, 20))), ("taken.jpg".to_string(), dated)];
    more.extend((0..60).map(|i| (format!("z{i}.jpg"), b"x".to_vec())));
    let (app, ids) = library_and(&more).await;
    let broken: Vec<&String> = (0..60).map(|i| &ids[&format!("bob/Pics/z{i}.jpg")]).collect();
    let (dated, plain) = (&ids["bob/Pics/taken.jpg"], &ids["bob/Pics/old.jpg"]);
    for (name, more, want) in [("dated", vec![plain, dated], json!(dated)), ("plain", vec![plain], json!(plain)), ("none", vec![], Value::Null)] {
        let files: Vec<&String> = broken.iter().copied().chain(more).collect();
        let g = post(&app, "/api/photos/albums", "bob", json!({"name": name, "files": files})).await;
        let id = g.json["id"].as_str().unwrap().to_string();
        let list = get(&app, "/api/photos/albums", Some("bob"), &[]).await.json;
        let card = list["albums"].as_array().unwrap().iter().find(|c| c["id"] == *id).unwrap().clone();
        assert_eq!((&card["count"], &card["cover"]["id"]), (&json!(files.len()), &want), "{name}: {card}");
        let page = get(&app, &format!("/api/photos/albums/bob/{id}"), Some("bob"), &[]).await.json;
        let first = page["photos"].as_array().unwrap().iter().find(|p| p["v"].is_string()).cloned().unwrap_or_default();
        assert_eq!((&first["id"], &first["v"]), (&card["cover"]["id"], &card["cover"]["v"]), "{name}: as its page");
    }
}

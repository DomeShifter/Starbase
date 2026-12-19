//! Card 364 slice 4c-1: every page that lists pictures from the index rows (Albums, one album,
//! a shared album, Places, Moments, Locked, the Shared page, the folder counts) answers 503 when
//! the index read fails, never an empty or partial list that the app (or a later step) could take
//! for the truth; the next try reads again and answers with the pictures. Counts of shared folders
//! built from a failed read are never kept.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};

/// The tests share one unlock state per user name for the whole process, so they run one after
/// the other (each locks "rdann" again at its end); no other test file uses these user names.
static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

/// ann/Trip (a.jpg, b.jpg), turned on and shared with bob; an album "Trip" of a.jpg shared with
/// bob; b.jpg is in ann's Locked folder (unlocked now). Waits until ann's list holds both.
async fn world(moment: bool) -> (Shared, Arc<Photos>, String, String) {
    let s = Store { root: tmp("index-read-503"), keep: 3, spaces: true };
    for (u, n) in [("rdboss", "Boss"), ("rdann", "Ann"), ("rdbob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    std::fs::create_dir_all(s.full("rdann/Trip")).unwrap();
    // a.jpg has a date and a place (so Places and Moments list it); b.jpg a date (it is Locked).
    let a_jpg = with_exif(&jpeg(&halves(60, 40)), &exif_block(1, "2024:07:14 18:30:05", Some(((51, 30, 36), 'N', (0, 7, 12), 'W'))));
    let b_jpg = with_exif(&jpeg(&halves(61, 40)), &exif_block(1, "2024:07:15 09:00:00", None));
    std::fs::write(s.full("rdann/Trip/a.jpg"), a_jpg).unwrap();
    std::fs::write(s.full("rdann/Trip/b.jpg"), b_jpg).unwrap();
    // A Moment needs a run of pictures: four more minutes on the same day as a.jpg (5 listed in all).
    let more = if moment { 4u32 } else { 0 };
    for i in 0..more {
        let p = with_exif(&jpeg(&halves(62 + i, 40)), &exif_block(1, &format!("2024:07:14 18:{}:00", 31 + i), None));
        std::fs::write(s.full(&format!("rdann/Trip/m{i}.jpg")), p).unwrap();
    }
    let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=rdann/Trip", Some("rdann"), &[], "").await.status, 200);
    let folder_id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "rdann/Trip").unwrap().0;
    sharing::set(
        &app.store,
        sharing::Item::Folder(&folder_id),
        &sharing::Share { people: vec![("rdbob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    let svc = service(&app.store).unwrap();
    let t = Instant::now();
    loop {
        let g = get(&app, "/api/photos?all=1", Some("rdann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        if g.json["photos"].as_array().map(Vec::len) == Some(2 + more as usize) && g.json["waiting"] == 0 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "not listed: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let g = post(&app, "/api/photos/albums", "rdann", json!({"name": "Trip", "files": [&ids["rdann/Trip/a.jpg"]]})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let album = g.json["id"].as_str().unwrap().to_string();
    let g = post(&app, &format!("/api/photos/albums/rdann/{album}/members"), "rdann", json!({"members": [["rdbob", "viewer"]]})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(post(&app, "/api/photos/locked/add", "rdann", json!({"files": [&ids["rdann/Trip/b.jpg"]]})).await.json["changed"], 1);
    assert_eq!(post(&app, "/api/photos/locked/unlock", "rdann", json!({"password": "rdannpassword"})).await.status, 200);
    (app, svc, album, ids["rdann/Trip/a.jpg"].clone())
}

/// Locks rdann again (the unlock state is kept for the whole test process) and asserts it.
async fn lock_again(app: &Shared) {
    assert_eq!(post(app, "/api/photos/locked/lock", "rdann", json!({})).await.json["unlocked"], false);
    assert_eq!(get(app, "/api/photos/locked", Some("rdann"), &[]).await.json["unlocked"], false, "rdann is locked again");
}

/// How many pictures a reply lists (the first list it carries).
fn listed(v: &Value) -> usize {
    ["photos", "albums", "places", "events", "shared"].iter().find_map(|k| v[k].as_array().map(Vec::len)).unwrap_or_else(|| panic!("no list in {v}"))
}

/// Each page: with a working read it answers 200 and lists what it should (positive control);
/// with a failing read it answers 503 with the usual error body; the next try answers as before.
#[tokio::test]
async fn pages_that_list_from_index_rows_answer_503_on_a_failed_read_and_recover() {
    let _one_at_a_time = GATE.lock().await;
    let (app, svc, album, _) = world(true).await;
    super::hold_index_lag(&app.store.root);
    // (who, url, how many pictures/cards the working read lists)
    let pages: Vec<(&str, String, usize)> = vec![
        ("rdann", "/api/photos/albums".to_string(), 1),
        ("rdann", format!("/api/photos/albums/{album}"), 1),
        ("rdbob", format!("/api/photos/albums/rdann/{album}"), 1),
        ("rdann", "/api/photos/places".to_string(), 1),
        ("rdann", "/api/photos/places?all=1".to_string(), 1),
        ("rdann", "/api/photos/events".to_string(), 1),
        ("rdann", "/api/photos/locked".to_string(), 1),
        ("rdbob", "/api/photos/shared".to_string(), 1),
        // Page two has no folder cards (no counts): its own picture rows are the only read.
        ("rdbob", "/api/photos/shared?after=1&limit=5".to_string(), 0),
    ];
    for (who, url, want) in &pages {
        let g = get(&app, url, Some(who), &[]).await;
        assert_eq!(g.status, 200, "{url}: positive control {}", g.json);
        let n = if url.contains("/shared") { g.json["folders"].as_array().map_or(0, Vec::len) } else { listed(&g.json) };
        assert_eq!(n, *want, "{url}: positive control listed {n}: {}", g.json);
        library::fail_next_rows(&svc);
        let g = get(&app, url, Some(who), &[]).await;
        assert_eq!(g.status, 503, "{url}: a failed index read answered {}: {}", g.status, g.json);
        assert!(g.json["error"].as_str().is_some_and(|m| !m.is_empty()), "{url}: no error message: {}", g.json);
        // Recovers on the next try: nothing is left set, nothing from the failure is kept.
        let g = get(&app, url, Some(who), &[]).await;
        assert_eq!(g.status, 200, "{url}: after the failure {}", g.json);
        let n = if url.contains("/shared") { g.json["folders"].as_array().map_or(0, Vec::len) } else { listed(&g.json) };
        assert_eq!(n, *want, "{url}: after the failure listed {n}: {}", g.json);
    }
    lock_again(&app).await;
}

/// The Shared page's folder cards carry counts from the shared folders' own rows: a failed read
/// is 503 on page one (the counts), and the card's count is the real number on the next try.
#[tokio::test]
async fn the_shared_page_never_shows_zero_counts_from_a_failed_read() {
    let _one_at_a_time = GATE.lock().await;
    let (app, svc, _, _) = world(false).await;
    super::hold_index_lag(&app.store.root);
    let g = get(&app, "/api/photos/shared", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(g.json["folders"][0]["count"], 1, "positive control (b.jpg is locked): {}", g.json);
    library::fail_next_rows(&svc);
    let g = get(&app, "/api/photos/shared", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 503, "{}", g.json);
    let g = get(&app, "/api/photos/shared", Some("rdbob"), &[]).await;
    assert_eq!(g.json["folders"][0]["count"], 1, "{}", g.json);
    lock_again(&app).await;
}

/// Card 364 slice 4c-2 review: the shared folders' counts are kept per generation; a failed read
/// answers 503 and is NOT kept, so the next poll counts again and the numbers are right.
#[tokio::test]
async fn a_failed_shared_count_is_503_and_never_kept() {
    let _one_at_a_time = GATE.lock().await;
    let (app, svc, _, _) = world(false).await;
    super::hold_index_lag(&app.store.root);
    // The folder is named by a stand-in for people it is shared with: compare the numbers.
    let counts = |g: &Got| g.json["shared_folders"].as_object().map(|m| m.values().cloned().collect::<Vec<_>>());
    let g = get(&app, "/api/photos?counts=1", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(counts(&g), Some(vec![json!(1)]), "positive control: bob's shared folder is counted");
    // A change (the journal moves): the next poll counts again, and that read fails.
    let a = svc.rows("rdann/Trip", false).into_iter().next().unwrap();
    svc.journal().note_photo(a.id);
    let before = library::shared_recounts(&svc, "rdbob");
    library::fail_next_rows(&svc);
    let g = get(&app, "/api/photos?counts=1", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 503, "{}", g.json);
    assert!(library::shared_recounts(&svc, "rdbob") > before, "the failed poll did not count the shared folders (the failure hit another read)");
    let g = get(&app, "/api/photos?counts=1", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(counts(&g), Some(vec![json!(1)]), "the failed count was kept: {}", g.json);
    lock_again(&app).await;
}

/// Card 364 slice 4c-2 review: a kept list that cannot be refreshed (its changed rows can't be
/// read) is rebuilt; when that rebuild fails too, the answer is 503, never the old or an empty list.
#[tokio::test]
async fn a_failed_refresh_followed_by_a_failed_rebuild_answers_503() {
    let _one_at_a_time = GATE.lock().await;
    let (app, svc, _, _) = world(false).await;
    super::hold_index_lag(&app.store.root);
    for url in ["/api/photos?all=1", "/api/photos?counts=1"] {
        let g = get(&app, url, Some("rdann"), &[]).await;
        assert_eq!(g.status, 200, "{url}: positive control {}", g.json);
        let a = svc.rows("rdann/Trip", false).into_iter().next().unwrap();
        svc.journal().note_photo(a.id);
        library::fail_next_by_id(&svc);
        library::fail_next_rows(&svc);
        let g = get(&app, url, Some("rdann"), &[]).await;
        assert_eq!(g.status, 503, "{url}: answered {}: {}", g.status, g.json);
        // The next try reads again and lists the one unlocked picture.
        let g = get(&app, url, Some("rdann"), &[]).await;
        assert_eq!(g.status, 200, "{url}: {}", g.json);
        assert_eq!(g.json["photos"].as_array().map(Vec::len).or(g.json["total"].as_u64().map(|n| n as usize)), Some(1), "{url}: {}", g.json);
    }
    lock_again(&app).await;
}

/// The all-photos reply carries the shared folders' counts for the side menu: with bob's list already
/// kept (nothing else to read), a failed read of the shared folders answers 503, never counts of 0.
#[tokio::test]
async fn the_all_photos_reply_answers_503_when_the_shared_counts_cannot_be_read() {
    let _one_at_a_time = GATE.lock().await;
    let (app, svc, _, _) = world(false).await;
    super::hold_index_lag(&app.store.root);
    let g = get(&app, "/api/photos?all=1", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(g.json["shared_folders"].as_object().map(|m| m.len()), Some(1), "positive control: {}", g.json);
    library::fail_next_rows(&svc);
    let g = get(&app, "/api/photos?all=1", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 503, "{}", g.json);
    let g = get(&app, "/api/photos?all=1", Some("rdbob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(g.json["shared_folders"].as_object().map(|m| m.len()), Some(1), "{}", g.json);
    lock_again(&app).await;
}

/// Card 364 slice 4c-1 review: a first-stage task that dies (Albums, Places, Moments, Locked)
/// answers 500 "server error", never an empty list; the next try lists the pictures again.
#[tokio::test]
async fn a_dead_first_stage_task_answers_500_not_an_empty_list() {
    let _one_at_a_time = GATE.lock().await;
    let (app, _, _, _) = world(true).await;
    super::hold_index_lag(&app.store.root);
    for url in ["/api/photos/albums", "/api/photos/places", "/api/photos/events", "/api/photos/locked"] {
        let g = get(&app, url, Some("rdann"), &[]).await;
        assert_eq!(g.status, 200, "{url}: positive control {}", g.json);
        let n = listed(&g.json);
        assert!(n > 0, "{url}: the control lists nothing: {}", g.json);
        super::albums::die_next_first_stage(&app.store);
        let g = get(&app, url, Some("rdann"), &[]).await;
        assert_eq!(g.status, 500, "{url}: a dead task answered {}: {}", g.status, g.json);
        let g = get(&app, url, Some("rdann"), &[]).await;
        assert_eq!((g.status, listed(&g.json)), (200, n), "{url}: after the failure {}", g.json);
    }
    lock_again(&app).await;
}

//! Card 335 J: Look-alike tests that set pictures up by SQL race the marks worker. A picture
//! with no stored marks is read by the worker, and its late `marks_save` overwrites what the
//! test wrote (lookalike_order_tests flaked 1 run in 20). The shared `pairs()` helper stores each
//! file's marks BEFORE the pair exists and checks the worker has nothing left to read.

use super::http::get;
use super::lookalike::{SAME, backfill_marks_batch, decide};
use super::lookalike_v3_tests::{app_with, left_to_read, pairs, store_marks};
use super::*;
use std::sync::Mutex;
use std::sync::mpsc::channel;

fn two_pictures() -> (Mutex<super::index::Index>, String, String) {
    let dir = std::env::temp_dir().join(format!("setuprace-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = super::index::Index::open(&dir.join("index.db")).unwrap();
    let t = |n: u32| format!("{n:064x}");
    for n in 0..2 {
        super::lookalike_tests::add_photo(&ix, n as usize, &t(n));
    }
    (Mutex::new(ix), t(0), t(1))
}

fn people_of(db: &Mutex<super::index::Index>, thumb: &str) -> Option<String> {
    let ix = db.lock().unwrap();
    ix.conn().query_row("SELECT people FROM lookalike_shot WHERE thumb = ?1", [thumb], |r| r.get(0)).unwrap()
}

/// Runs one marks batch whose read of every file is held until `mid` has run (an ordering, not
/// a sleep): the worker "gets there late". Returns how many pictures the batch tried.
fn batch_held_while(db: &Mutex<super::index::Index>, mid: impl FnOnce()) -> usize {
    let (started_tx, started_rx) = channel::<()>();
    let (go_tx, go_rx) = channel::<()>();
    let (started_tx, go_rx) = (Mutex::new(started_tx), Mutex::new(go_rx));
    let tries = Mutex::new(std::collections::HashMap::new());
    let read = |_: &str, _: bool| -> std::io::Result<Vec<u8>> {
        let _ = started_tx.lock().unwrap().send(());
        let _ = go_rx.lock().unwrap().recv_timeout(std::time::Duration::from_secs(20));
        Ok(b"not a picture".to_vec())
    };
    std::thread::scope(|s| {
        let h = s.spawn(|| backfill_marks_batch(db, &tries, 32, &|| false, &read));
        if started_rx.recv_timeout(std::time::Duration::from_secs(20)).is_ok() {
            mid();
        }
        let _ = go_tx.send(());
        let _ = go_tx.send(());
        h.join().unwrap()
    })
}

/// The OLD setup: the pair is written first, the marks are not stored. The worker's read is
/// under way when the test writes its people; the worker's late save then erases them.
#[test]
fn old_setup_late_worker_overwrites_the_test_marks() {
    let (db, a, b) = two_pictures();
    {
        let ix = db.lock().unwrap();
        ix.conn().execute("INSERT INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, 1)", [&a, &b]).unwrap();
        decide(&ix, &a, &b, SAME, "saved", 0, 0.9).unwrap();
        ix.conn().execute("INSERT INTO lookalike_shot(thumb, subsec, scan) VALUES(?1, NULL, 'abc')", [&a]).unwrap();
    }
    let tried = batch_held_while(&db, || {
        let ix = db.lock().unwrap();
        assert_eq!(ix.conn().execute("UPDATE lookalike_shot SET people = '[\"Ann\"]' WHERE thumb = ?1", [&a]).unwrap(), 1);
    });
    assert_eq!(tried, 2, "the worker read both pictures");
    assert_eq!(people_of(&db, &a), None, "the late save erased the test's people (the race this card closes)");
}

/// The NEW order: marks stored first, then the pair. Nothing is left to read, so a worker that
/// runs late reads nothing and the test's people stay.
#[test]
fn marks_stored_before_the_pair_leave_the_worker_nothing_to_read() {
    let (db, a, b) = two_pictures();
    {
        let ix = db.lock().unwrap();
        store_marks(&ix, &a, "f/0.jpg", b"not a picture");
        store_marks(&ix, &b, "f/1.jpg", b"not a picture");
        ix.conn().execute("INSERT INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, 1)", [&a, &b]).unwrap();
        decide(&ix, &a, &b, SAME, "saved", 0, 0.9).unwrap();
        assert!(left_to_read(&ix, &[a.as_str(), b.as_str()]).is_empty(), "marks stored first: nothing to read");
        assert_eq!(ix.conn().execute("UPDATE lookalike_shot SET people = '[\"Ann\"]' WHERE thumb = ?1", [&a]).unwrap(), 1);
    }
    let tried = batch_held_while(&db, || panic!("the worker read a picture whose marks were stored"));
    assert_eq!(tried, 0);
    assert_eq!(people_of(&db, &a).as_deref(), Some("[\"Ann\"]"));
}

/// Through the real app: `pairs()` over pictures with NO stored marks (the shots and the
/// worker's own pairs wiped) stores them before the pairs and leaves nothing stale.
#[tokio::test]
async fn pairs_helper_stores_marks_before_the_pairs() {
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54))];
    let (app, th) = app_with("setup-race", &["ada"], &f).await;
    let svc = service(&app.store).unwrap();
    svc.with_db(|ix| {
        ix.conn().execute("DELETE FROM lookalike_pair", []).unwrap();
        ix.conn().execute("DELETE FROM lookalike_shot", []).unwrap();
    });
    pairs(&app, &th, &[("ada/T/a.jpg", "ada/T/b.jpg", "saved")]);
    let v: Vec<Option<i64>> = ["ada/T/a.jpg", "ada/T/b.jpg"]
        .iter()
        .map(|p| svc.with_db(|ix| ix.conn().query_row("SELECT marks_version FROM lookalike_shot WHERE thumb = ?1", [&th[*p]], |r| r.get(0)).unwrap()))
        .collect();
    assert_eq!(v, vec![Some(super::copy_marks::MARKS_VERSION); 2]);
}

/// Card 335 J (an_unstamped_keep_bins_nothing_unless_exact flaked 1 in 40): the answer can say
/// `checking: done 1 of 2` with no groups yet. `checked_lookalikes` waits for done == total
/// (state, not sleeps) and so never hands such an answer back; a stale first answer is shown by
/// reading before the pictures are sketched.
#[tokio::test]
async fn checked_lookalikes_answers_only_once_every_picture_is_checked() {
    use super::lookalike_v3_tests::checked_lookalikes;
    let f = [("ada/T/a.jpg", (80, 60)), ("ada/T/b.jpg", (72, 54))];
    let (app, th) = app_with("setup-race-checked", &["ada"], &f).await;
    let svc = service(&app.store).unwrap();
    // One picture is not sketched yet (as right after setup): a raw read says 0 of 2 or 1 of 2.
    svc.with_db(|ix| ix.conn().execute("DELETE FROM lookalike_hash WHERE thumb = ?1", [&th["ada/T/b.jpg"]]).unwrap());
    let raw = get(&app, "/api/photos/lookalikes", Some("ada"), &[]).await;
    let raw_done = raw.json["checking"]["done"].as_u64();
    let g = checked_lookalikes(&app, "ada", "/api/photos/lookalikes").await;
    assert_eq!(g.json["checking"]["done"], g.json["checking"]["total"], "{}", g.json);
    assert!(raw_done.is_some(), "setup: the raw answer has a checking block: {}", raw.json);
}

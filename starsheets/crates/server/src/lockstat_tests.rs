use super::*;
use std::time::Duration;

static ONE: TimedMutex = TimedMutex::new();

/// Card 312 S0: a caller that waits behind a held lock records a wait at least as long as the hold.
#[tokio::test]
async fn waiting_behind_a_held_lock_shows_as_wait_ms() {
    let (_, acc) = scope(async {
        let holder = std::thread::spawn(|| {
            let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
            std::thread::sleep(Duration::from_millis(300));
        });
        std::thread::sleep(Duration::from_millis(50));
        spawn_blocking(|| drop(ONE.lock().unwrap_or_else(|e| e.into_inner()))).await.unwrap();
        holder.join().unwrap();
    })
    .await;
    assert!(acc.wait_ms() >= 200, "waited {} ms", acc.wait_ms());
    assert_eq!(acc.takes(), 1);
}

/// An uncontended take logs about nothing, and the hold is what the caller kept it for.
#[tokio::test]
async fn an_uncontended_lock_shows_about_zero_wait() {
    static FREE: TimedMutex = TimedMutex::new();
    let (_, acc) = scope(async {
        spawn_blocking(|| {
            let _g = FREE.lock().unwrap_or_else(|e| e.into_inner());
            std::thread::sleep(Duration::from_millis(120));
        })
        .await
        .unwrap();
    })
    .await;
    assert!(acc.wait_ms() < 20, "waited {} ms", acc.wait_ms());
    assert!(acc.hold_ms() >= 100, "held {} ms", acc.hold_ms());
}

#[test]
fn a_background_hold_over_100_ms_logs_one_line_and_a_short_one_none() {
    static BG: TimedMutex = TimedMutex::new();
    // Never clear TEST_LINES: it is process-wide and parallel tests read their own lines from it (card 335).
    let short_at = format!("at=lockstat_tests.rs:{} ", line!() + 1);
    drop(BG.lock().unwrap());
    assert!(TEST_LINES.lock().unwrap().iter().all(|l| !l.contains(&short_at)), "short hold logs nothing");
    {
        let _g = BG.lock().unwrap();
        std::thread::sleep(Duration::from_millis(150));
    }
    let lines = TEST_LINES.lock().unwrap().clone();
    assert!(lines.iter().any(|l| l.starts_with("lock job=") && l.contains("hold_ms=1")), "{lines:?}");
}

#[test]
fn route_label_keeps_two_segments_and_no_file_names() {
    assert_eq!(route_label("GET", "/api/files/secret/plan.xlsx"), "GET /api/files");
    assert_eq!(route_label("GET", "/healthz"), "GET /healthz/");
}

/// Card 312 S2b: a Photos route keeps its route word (never a file id), and a background hold
/// names the line that took the lock.
#[test]
fn photos_routes_keep_their_word_and_a_job_line_names_its_code() {
    assert_eq!(route_label("GET", "/api/photos/people/p12/faces"), "GET /api/photos/people");
    assert_eq!(route_label("POST", "/api/photos/albums/a1/add"), "POST /api/photos/albums");
    assert_eq!(route_label("GET", "/api/photos/thumb/f9/256"), "GET /api/photos/thumb");
    assert_eq!(route_label("GET", "/api/photos/secretname"), "GET /api/photos", "an unknown word is left out");
    assert_eq!(route_label("GET", "/api/files/secret/plan.xlsx"), "GET /api/files");
    static JOB: TimedMutex = TimedMutex::new();
    {
        let _g = JOB.lock().unwrap();
        std::thread::sleep(Duration::from_millis(150));
    }
    let lines = TEST_LINES.lock().unwrap().clone();
    assert!(lines.iter().any(|l| l.starts_with("lock job=") && l.contains(" at=lockstat_tests.rs:")), "{lines:?}");
}

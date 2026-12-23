//! Card 379 B4: checks of `/api/storage` that no test covered before the code moved here.

use serde_json::json;

use super::chosen_root;
use crate::guard;
use crate::tests::{app, owned, post, send};

/// People's own folders and the shared drives (`+<id>`) are Starbase's own: the owner is not
/// offered them, and can't put the files inside a person's folder. `+Music` is no drive's id: only the
/// rule for `+` keeps it out, and not the one for drives they are not in.
#[tokio::test]
async fn the_owner_is_not_offered_starbases_own_folders() {
    let (app, ip, boss) = owned().await;
    for dir in ["boss/Inner", "+202612", "+Music", "Elsewhere"] {
        std::fs::create_dir_all(app.base.join(dir)).unwrap();
    }
    let r = send(&app, &ip, "GET", "/api/storage", &boss, &[], vec![]).await;
    assert_eq!((r.status, &r.json["folders"]), (200, &json!(["Elsewhere"])), "{}", r.json);
    let r = post(&app, &ip, "/api/storage", &boss, json!({"folder": "boss/Inner", "mode": "move"})).await;
    assert_eq!((r.status, r.json["error"].as_str()), (400, Some("That folder belongs to Starbase itself. Pick another one.")));
    assert_eq!(chosen_root(&app.base), None, "the folder in use is unchanged");
}

/// Before setup: guesses at the setup code run out here as they do on the setup page.
#[tokio::test]
async fn guesses_at_the_setup_code_run_out() {
    let app = app(true);
    let ip = "10.79.4.1";
    // Time stands still for this address, so a slow machine can't refill a try mid-test.
    guard::LIMITS.freeze_key_part(ip);
    for i in 0..10 {
        let r = send(&app, ip, "GET", &format!("/api/storage?code=wrong{i}"), "", &[], vec![]).await;
        assert_eq!((r.status, &r.json["locked"], &r.json["folders"]), (200, &json!(true), &json!([])), "try {i}: {}", r.json);
    }
    let r = send(&app, ip, "GET", "/api/storage?code=wrong", "", &[], vec![]).await;
    assert_eq!(r.status, 429, "{}", r.json);
}

//! Card 245: People's "Finding faces" numbers count only the pictures the asking account can see.

use super::http::{get, send};
use super::people_tests::one_picture;
use super::*;
use crate::Shared;

/// (done, all) of the progress in People's list and in the plain `faces` state, for `who`.
async fn counts(app: &Shared, who: &str) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for uri in ["/api/photos/people", "/api/photos/faces"] {
        let g = get(app, uri, Some(who), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        out.push((g.json["progress"]["done"].as_u64().unwrap(), g.json["progress"]["all"].as_u64().unwrap()));
    }
    out
}

#[tokio::test]
async fn progress_counts_only_pictures_the_account_can_see() {
    let (app, root, _) = one_picture("people-progress", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    // Ada (owner of the picture): one picture, looked at.
    assert_eq!(counts(&app, "ada").await, [(1, 1), (1, 1)]);
    // Bob has no pictures: never Ada's totals.
    assert_eq!(counts(&app, "bob").await, [(0, 0), (0, 0)]);
    // Shared with Bob by name: still not his to count (card 345 S2b, James 18 Dec: a picture
    // shared by name shows only in Shared with me, never in People).
    let id = app.store.index().iter().find(|(_, p)| *p == "ada/Pics/x.jpg").map(|(id, _)| id.clone()).unwrap();
    let g = send(&app, "POST", &format!("/api/files/{id}/sharing"), Some("ada"), &[], &json!({"people": {"bob": "view"}}).to_string()).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(counts(&app, "bob").await, [(0, 0), (0, 0)]);
    assert_eq!(counts(&app, "ada").await, [(1, 1), (1, 1)]);
    let _ = std::fs::remove_dir_all(root);
}

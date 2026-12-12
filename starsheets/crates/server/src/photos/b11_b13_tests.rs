//! Card 331 B11 + B13. B11: a database error in Look-alikes or Duplicates is a 503 ("try again"),
//! never an empty answer with 200. B13: the viewer's Info panel lists only the faces People itself
//! shows (not a picture moved outside the Photos folders).

use super::http::get;
use super::people_tests::one_picture;
use super::*;

/// Breaks the table both pages read their "not a duplicate" marks from (an injected DB error).
fn break_marks(app: &crate::Shared) {
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute_batch("DROP TABLE lookalike_dismissed").unwrap());
}

#[tokio::test]
async fn a_database_error_in_lookalikes_or_duplicates_is_a_503_not_an_empty_answer() {
    let (app, root, _) = one_picture("b11-dberr", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    // (Look-alikes keeps its last answer while nothing changed, so it is first asked after the error.)
    assert_eq!(get(&app, "/api/photos/duplicates", Some("ada"), &[]).await.status, 200, "works before the error");
    break_marks(&app);
    for uri in ["/api/photos/lookalikes", "/api/photos/duplicates"] {
        let g = get(&app, uri, Some("ada"), &[]).await;
        assert_eq!(g.status, 503, "{uri}: {}", g.json);
        assert!(g.json["error"].as_str().is_some_and(|m| m.contains("Try again")), "{uri}: {}", g.json);
    }
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn the_info_panel_lists_no_faces_from_a_picture_people_hides() {
    let (app, root, _) = one_picture("b13-info", &[[1.0, 0.0, 0.0, 0.0]], false).await;
    let id = app.store.index().iter().find(|(_, p)| *p == "ada/Pics/x.jpg").map(|(id, _)| id.clone()).unwrap();
    let info = |app: &crate::Shared, id: &str| {
        let (app, id) = (app.clone(), id.to_string());
        async move { get(&app, &format!("/api/photos/faces/{id}"), Some("ada"), &[]).await.json }
    };
    assert_eq!(info(&app, &id).await["unnamed"], 1, "in the Photos folder: its face is listed");
    // Moved outside every Photos folder: People hides it, so the Info panel must too.
    let g = super::http::send(&app, "POST", &format!("/api/files/{id}/move?folder=ada"), Some("ada"), &[], "").await;
    assert_eq!(g.status, 200, "{}", g.json);
    let l = get(&app, "/api/photos/people", Some("ada"), &[]).await.json;
    assert_eq!(l["groups"].as_array().map_or(0, Vec::len), 0, "People hides it: {l}");
    let i = info(&app, &id).await;
    assert_eq!((i["unnamed"].clone(), i["people"].clone()), (json!(0), json!([])), "{i}");
    let _ = std::fs::remove_dir_all(root);
}

//! Card 312 S5b: `GET /api/home-start` gives exactly the start fields `GET /api/files` gives the same
//! person (whose space, owner or not, where My files and Photos are), with no file tree, so a
//! Photos start can open Photos before the full list is there.

use super::*;
use crate::tests::send;

const FIELDS: [&str; 4] = ["space", "admin", "my_files_library", "photo_library"];

/// A store (people's own folders on or off) with owner ann, plain users bob and vic, and the app
/// around it (sign-in on or off). Sessions: (ann, bob, vic) cookies, empty without sign-in.
fn setup(spaces: bool, sign_in: bool) -> (Shared, [String; 3]) {
    let dir = std::env::temp_dir().join(format!("starsheets-homestart-{}", store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let s = store::Store { root: dir.clone(), keep: 2, spaces };
    std::fs::create_dir_all(s.meta()).unwrap();
    let mut cookies: [String; 3] = Default::default();
    if sign_in {
        for (i, u) in ["ann", "bob", "vic"].into_iter().enumerate() {
            auth::add(&s, u, u, &format!("{u}password")).unwrap();
            cookies[i] = format!("{}={}", COOKIE, auth::new_session(&s, u).unwrap());
        }
    }
    (Arc::new(App::for_test(s).auth(sign_in).build()), cookies)
}

/// Both answers for one cookie: (files status, files fields, start status, start whole answer).
async fn both(app: &Shared, cookie: &str) -> (u16, Value, u16, Value) {
    let files = send(app, "10.31.2.5", "GET", "/api/files", cookie, &[], vec![]).await;
    let start = send(app, "10.31.2.5", "GET", "/api/home-start", cookie, &[], vec![]).await;
    let picked: serde_json::Map<String, Value> =
        FIELDS.iter().filter_map(|k| files.json.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    (files.status, Value::Object(picked), start.status, start.json)
}

#[tokio::test]
async fn home_start_matches_the_file_list_for_each_person() {
    let (app, [ann, bob, vic]) = setup(true, true);
    // Vic's Photos is a folder of her own (a saved choice), so the fields are not all defaults.
    std::fs::create_dir_all(app.store.full("vic/Library")).unwrap();
    let put = send(
        &app,
        "10.31.2.5",
        "PUT",
        "/api/library-roots",
        &vic,
        &[("Content-Type", "application/json")],
        json!({"my_files": null, "photos": {"folder": "/Library"}}).to_string().into_bytes(),
    )
    .await;
    assert_eq!(put.status, 200, "{:?}", put.json);
    for (who, cookie) in [("ann", &ann), ("bob", &bob), ("vic", &vic)] {
        let (fs, files, ss, start) = both(&app, cookie).await;
        assert_eq!((fs, ss), (200, 200), "{who}");
        assert_eq!(files["space"], json!(who), "{who}: the list names the space (positive control)");
        assert_eq!(start, files, "{who}: the start answer is the list's start fields, nothing more");
    }
    let (_, _, _, vic_start) = both(&app, &vic).await;
    assert_eq!(vic_start["photo_library"], json!("vic/Library"), "a saved Photos folder comes through");
    let (_, _, _, ann_start) = both(&app, &ann).await;
    assert_eq!(ann_start["admin"], json!(true), "the owner");
    let (_, bob_files, _, bob_start) = both(&app, &bob).await;
    assert_eq!((bob_start["admin"].clone(), bob_files["admin"].clone()), (json!(false), json!(false)), "not the owner");
}

#[tokio::test]
async fn home_start_refuses_the_signed_out_as_the_file_list_does() {
    let (app, _) = setup(true, true);
    let (fs, _, ss, start) = both(&app, "").await;
    assert_eq!((fs, ss), (401, 401));
    assert!(start.get("space").is_none(), "nothing about anyone: {start}");
}

#[tokio::test]
async fn home_start_with_own_folders_off_matches_the_file_list() {
    let (app, [ann, bob, _]) = setup(false, true);
    for (who, cookie) in [("ann", &ann), ("bob", &bob)] {
        let (fs, files, ss, start) = both(&app, cookie).await;
        assert_eq!((fs, ss), (200, 200), "{who}");
        assert_eq!(files["space"], json!(who), "{who}: positive control");
        assert!(files.get("photo_library").is_none(), "{who}: no library roots without own folders");
        assert_eq!(start, files, "{who}");
    }
}

#[tokio::test]
async fn home_start_without_sign_in_gives_no_fields_as_the_file_list() {
    let (app, _) = setup(false, false);
    let (fs, files, ss, start) = both(&app, "").await;
    assert_eq!((fs, ss), (200, 200));
    assert_eq!(files, json!({}), "the list names no space without sign-in");
    assert_eq!(start, json!({}));
}

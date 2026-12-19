//! Card 336 S4b-1: the library and folders arms (accounts/library.rs) answer through their route-table
//! rows over the real HTTP router: signed out, signed in (positive control), and the wrong method.

use super::tests::{owned, send};
use super::*;

/// One request per family arm: (method, path, a body that is right for it).
const ARMS: &[(&str, &str, &str)] = &[
    ("POST", "/api/library-folders", r#"{"my_files":null,"folder":""}"#),
    ("GET", "/api/avatar/boss", ""),
    ("GET", "/api/words", ""),
    ("GET", "/api/library-paths", ""),
    ("GET", "/api/server-folders", ""),
    ("GET", "/api/home-start", ""),
    ("GET", "/api/library-roots", ""),
    ("GET", "/api/link-preview/settings", ""),
    ("GET", "/api/link-preview", ""),
    ("GET", "/api/bin-purge", ""),
];

#[tokio::test]
async fn every_library_arm_answers_signed_in_and_refuses_signed_out() {
    let (app, ip, boss) = owned().await;
    for (m, path, body) in ARMS {
        // Positive control first: the same request, signed in as the owner, is answered.
        let ok = send(&app, &ip, m, path, &boss, &[], body.as_bytes().to_vec()).await;
        assert!(matches!(ok.status, 200 | 204), "{m} {path} signed in: {} {:?}", ok.status, ok.json);
        // Signed out: refused, and nothing else answers.
        let out = send(&app, &ip, m, path, "", &[], body.as_bytes().to_vec()).await;
        assert!(matches!(out.status, 401 | 403), "{m} {path} signed out: {} {:?}", out.status, out.json);
    }
}

#[tokio::test]
async fn a_library_arm_with_the_wrong_method_is_not_answered() {
    let (app, ip, boss) = owned().await;
    for (m, path) in [
        ("GET", "/api/library-folders"),
        ("DELETE", "/api/library-paths"),
        ("POST", "/api/library-roots"),
        ("PUT", "/api/server-folders/x"),
        ("POST", "/api/home-start"),
        ("POST", "/api/link-preview"),
        ("PUT", "/api/bin-purge"),
    ] {
        let signed = send(&app, &ip, m, path, &boss, &[], b"{}".to_vec()).await;
        assert_eq!(signed.status, 404, "{m} {path} signed in: {:?}", signed.json);
        let out = send(&app, &ip, m, path, "", &[], b"{}".to_vec()).await;
        assert_eq!(out.status, 401, "{m} {path} signed out: {:?}", out.json);
    }
}

#[tokio::test]
async fn avatar_and_words_answer_every_method_themselves() {
    let (app, ip, boss) = owned().await;
    // avatar: a method it has no arm for is 405, not a route miss; a longer path is 404.
    assert_eq!(send(&app, &ip, "PUT", "/api/avatar", &boss, &[], vec![]).await.status, 405);
    assert_eq!(send(&app, &ip, "GET", "/api/avatar/boss/x", &boss, &[], vec![]).await.status, 404);
    assert_eq!(send(&app, &ip, "GET", "/api/avatar/nobody", &boss, &[], vec![]).await.status, 404);
    assert_eq!(send(&app, &ip, "GET", "/api/avatar/boss", &boss, &[], vec![]).await.status, 204, "no picture yet");
    assert_eq!(send(&app, &ip, "PUT", "/api/avatar", "", &[], vec![]).await.status, 401);
    // words: add, list, remove (positive control), and a wrong method.
    let added = send(&app, &ip, "POST", "/api/words", &boss, &[], br#"{"word":"s336word"}"#.to_vec()).await;
    assert_eq!(added.status, 200, "{:?}", added.json);
    assert_eq!(send(&app, &ip, "GET", "/api/words", &boss, &[], vec![]).await.json["words"], json!(["s336word"]));
    assert_eq!(send(&app, &ip, "PATCH", "/api/words", &boss, &[], vec![]).await.status, 405);
    assert_eq!(send(&app, &ip, "DELETE", "/api/words/s336word", &boss, &[], vec![]).await.json["words"], json!([]));
}

#[tokio::test]
async fn link_preview_settings_and_bin_purge_are_for_the_owner() {
    let (app, ip, boss) = owned().await;
    let made =
        send(&app, &ip, "POST", "/api/users", &boss, &[], br#"{"username":"s336sam","name":"Sam","password":"s336sampassword"}"#.to_vec()).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    let login = send(&app, &ip, "POST", "/api/login", "", &[], br#"{"username":"s336sam","password":"s336sampassword"}"#.to_vec()).await;
    let sam = super::tests::cookie_of(&login);
    assert!(!sam.is_empty());
    // Positive control: the owner switches link previews on and reads the Bin clean-up state.
    let on = send(&app, &ip, "POST", "/api/link-preview/settings", &boss, &[], br#"{"on":true}"#.to_vec()).await;
    assert_eq!((on.status, on.json["on"].clone()), (200, json!(true)), "{:?}", on.json);
    assert_eq!(send(&app, &ip, "GET", "/api/bin-purge", &boss, &[], vec![]).await.status, 200);
    // Another person may read the setting but not change it, and may not touch the Bin clean-up.
    assert_eq!(send(&app, &ip, "GET", "/api/link-preview/settings", &sam, &[], vec![]).await.json["on"], json!(true));
    let off = send(&app, &ip, "POST", "/api/link-preview/settings", &sam, &[], br#"{"on":false}"#.to_vec()).await;
    assert_eq!(off.status, 403, "{:?}", off.json);
    assert_eq!(send(&app, &ip, "GET", "/api/link-preview/settings", &boss, &[], vec![]).await.json["on"], json!(true), "still on");
    assert_eq!(send(&app, &ip, "GET", "/api/bin-purge", &sam, &[], vec![]).await.status, 403);
    assert_eq!(send(&app, &ip, "POST", "/api/server-folders", &sam, &[], br#"{"path":"x"}"#.to_vec()).await.status, 403);
}

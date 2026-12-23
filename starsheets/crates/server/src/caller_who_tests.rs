//! Card 336 S6: with sign-in off nobody is asking, whatever name the address carries.
use serde_json::json;

use crate::tests::{app, post, send};

#[tokio::test]
async fn a_made_up_who_is_nobody_with_sign_in_off() {
    let (app, ip) = (app(false), "10.9.9.7");
    // An upload begun with a name in the address is listed for whoever asks, with a name or without.
    let up = post(&app, ip, "/api/files/uploads?name=Big.bin&size=5&as_is=1&who=mallory", "", json!(null)).await;
    assert!(up.status < 300, "{} {:?}", up.status, up.json);
    for uri in ["/api/files/uploads", "/api/files/uploads?who=mallory", "/api/files/uploads?who=eve"] {
        let l = send(&app, ip, "GET", uri, "", &[], vec![]).await;
        assert_eq!((l.status, &l.json["uploads"][0]["upload"]), (200, &up.json["upload"]), "{uri}: {:?}", l.json);
    }
    // A job of many files: the same.
    let id = send(&app, ip, "POST", "/api/files?name=Sums.txt", "", &[], b"one".to_vec()).await.json["id"].clone();
    let g = post(&app, ip, "/api/files/batch?who=mallory", "", json!({"op": "bin", "ids": [id]})).await;
    assert_eq!(g.status, 202, "{:?}", g.json);
    let job = g.json["job"].as_str().unwrap();
    for tail in ["", "?who=mallory", "?who=eve"] {
        let r = send(&app, ip, "GET", &format!("/api/files/batch/{job}{tail}"), "", &[], vec![]).await;
        assert_eq!(r.status, 200, "{tail}: {:?}", r.json);
    }
    assert_eq!(send(&app, ip, "GET", "/api/files/batch/nojob", "", &[], vec![]).await.status, 404, "control: no such job");
}

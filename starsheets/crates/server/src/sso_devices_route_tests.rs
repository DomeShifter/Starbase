//! Card 336 S4b-3a: single sign-on and desktop-app sign-in (accounts/sso.rs, accounts/device_api.rs)
//! answer through their route-table rows over the real HTTP router: accounts switched OFF (local
//! mode) for one arm of each family, accounts on with no sign-in service, and the positive control
//! that the device arm answers a real request.

use super::tests::{app, owned, post, send};
use super::*;

#[tokio::test]
async fn with_accounts_off_the_sso_arm_says_it_is_not_set_up() {
    let app = app(false);
    let g = send(&app, "10.9.0.1", "GET", "/api/oidc/login", "", &[], vec![]).await;
    assert_eq!((g.status, g.json["error"].clone()), (404, json!("Single sign-on isn't set up on this server.")), "{:?}", g.json);
    // Every arm and any other word under oidc/ answers the same, with no sign-in asked for.
    for (m, p) in [("POST", "/api/oidc/link"), ("GET", "/api/oidc/callback"), ("POST", "/api/oidc/unlink"), ("DELETE", "/api/oidc/x/y")] {
        let g = send(&app, "10.9.0.1", m, p, "", &[], vec![]).await;
        assert_eq!((g.status, g.json["error"].clone()), (404, json!("Single sign-on isn't set up on this server.")), "{m} {p}: {:?}", g.json);
    }
}

#[tokio::test]
async fn with_accounts_off_the_devices_arm_says_there_is_nothing_to_connect_to() {
    let app = app(false);
    for (m, p) in [
        ("POST", "/api/devices/start"),
        ("POST", "/api/devices/poll"),
        ("GET", "/api/devices/code"),
        ("GET", "/api/devices"),
        ("GET", "/api/devices/x"),
    ] {
        let g = send(&app, "10.9.0.2", m, p, "", &[], b"{}".to_vec()).await;
        assert_eq!(g.status, 400, "{m} {p}: {:?}", g.json);
        assert!(g.json["error"].as_str().is_some_and(|e| e.starts_with("Sign-in is off on this server")), "{m} {p}: {:?}", g.json);
    }
}

#[tokio::test]
async fn with_accounts_on_each_arm_answers_as_the_old_one_did() {
    let (app, ip, boss) = owned().await;
    // No sign-in service on this server: every oidc word is a 404, signed in or out.
    for cookie in ["", boss.as_str()] {
        for (m, p) in
            [("GET", "/api/oidc/login"), ("POST", "/api/oidc/link"), ("POST", "/api/oidc/unlink"), ("GET", "/api/oidc"), ("PUT", "/api/oidc/x/y")]
        {
            let g = send(&app, &ip, m, p, cookie, &[], b"{}".to_vec()).await;
            assert_eq!(g.status, 404, "{m} {p}: {:?}", g.json);
        }
    }
    // Positive control: the devices arm answers a real request (a code to show the person) ...
    let g = post(&app, &ip, "/api/devices/start", "", json!({"name": "s336g laptop"})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert!(g.json["device_code"].as_str().is_some_and(|c| !c.is_empty()) && g.json["user_code"].is_string(), "{:?}", g.json);
    // ... a poll for a code nobody made is 404, and the arms that need a person say sign in.
    let g = post(&app, &ip, "/api/devices/poll", "", json!({"device_code": "nobody"})).await;
    assert_eq!((g.status, g.json["status"].clone()), (404, json!("unknown")), "{:?}", g.json);
    for (m, p) in [("GET", "/api/devices/code?code=x"), ("POST", "/api/devices/approve"), ("GET", "/api/devices"), ("DELETE", "/api/devices?id=x")] {
        let g = send(&app, &ip, m, p, "", &[], b"{}".to_vec()).await;
        assert_eq!(g.status, 401, "{m} {p} signed out: {:?}", g.json);
    }
    // Any other word under devices/ is a 404, signed in or out.
    for cookie in ["", boss.as_str()] {
        for (m, p) in [("GET", "/api/devices/x"), ("POST", "/api/devices/start/x"), ("PUT", "/api/devices")] {
            let g = send(&app, &ip, m, p, cookie, &[], b"{}".to_vec()).await;
            assert_eq!(g.status, 404, "{m} {p}: {:?}", g.json);
        }
    }
}

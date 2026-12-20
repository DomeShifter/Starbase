//! Card 336 S4c: the gap the security review of #1333 named: nothing pinned what happens when a
//! MEMBER asks for ANOTHER person's connected desktop apps (`/api/devices`, accounts/device_api.rs).
//!
//! For each devices route that names a person or a device (the list `GET devices`, removing one
//! `DELETE devices?id=`, the app removing itself `DELETE devices?id=this`, and longer paths
//! `devices/<id>`): a member on their own devices is allowed; on another member's or the owner's
//! devices, by name or device id in the path, the query or the body, they are refused and the
//! reply is byte for byte the reply for a person or device that does not exist (nothing about the
//! other person's devices: no names, ids, counts, times). The owner on a member's devices is
//! pinned as main allows it today. Signed out: 401, nothing changed.
//!
//! Through the real HTTP router (rule 13). Every "still there" check first sees the device there
//! (a positive control on the same read).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use crate::accounts_handover_tests::fresh_ip;
use crate::tests::{Got, SAME, owned, send};
use crate::user_once_tests::account;

/// Names of their own (the try limits per name are shared by every test in the process).
const MARA: &str = "dvmara";
const NELL: &str = "dvnell";
/// A person and a device id that do not exist.
const NOBODY: &str = "dvnobody";
const NO_ID: &str = "nosuchdevice";

struct World {
    app: crate::Shared,
    boss: String,
    mara: String,
    /// Mara's own desktop app: its token (bearer) and id.
    mara_token: String,
    mara_id: String,
    /// Nell's and the owner's desktop apps: (id, name).
    nell_dev: (String, String),
    boss_dev: (String, String),
}

/// The owner "boss", the members Mara and Nell, each with one desktop app (made in the store:
/// the HTTP sign-in flow for apps is pinned in main_tests).
async fn world() -> World {
    let (app, ip, boss) = owned().await;
    let mara = account(&app, &ip, &boss, MARA).await;
    let _nell = account(&app, &ip, &boss, NELL).await;
    let mara_token = crate::devices::new_token(&app.store, MARA, "s336j Mara laptop", false).unwrap();
    crate::devices::new_token(&app.store, NELL, "s336j Nell laptop", false).unwrap();
    crate::devices::new_token(&app.store, "boss", "s336j Boss laptop", false).unwrap();
    let one = |who: &str| {
        let l = crate::devices::list(&app.store, who, None);
        assert_eq!(l.len(), 1, "{who} has one app: {l:?}");
        (l[0]["id"].as_str().unwrap().to_string(), l[0]["name"].as_str().unwrap().to_string())
    };
    let (mara_id, _) = one(MARA);
    let (nell_dev, boss_dev) = (one(NELL), one("boss"));
    World { app, boss, mara, mara_token, mara_id, nell_dev, boss_dev }
}

impl World {
    async fn ask(&self, method: &str, uri: &str, cookie: &str, bearer: Option<&str>, body: Option<serde_json::Value>) -> Got {
        let auth = bearer.map(|t| format!("Bearer {t}"));
        let mut extra: Vec<(&str, &str)> = Vec::new();
        if !cookie.is_empty() {
            extra.push(SAME);
        }
        if let Some(a) = &auth {
            extra.push(("authorization", a));
        }
        let body = body.map(|v| serde_json::to_vec(&v).unwrap()).unwrap_or_default();
        send(&self.app, &fresh_ip(), method, uri, cookie, &extra, body).await
    }

    /// The ids of `who`'s apps, read from the store (not through the route under test).
    fn ids(&self, who: &str) -> Vec<String> {
        crate::devices::list(&self.app.store, who, None).iter().map(|d| d["id"].as_str().unwrap().to_string()).collect()
    }
}

/// Nothing about `dev` (id, name) is in the reply.
fn tells_nothing(g: &Got, dev: &(String, String), what: &str) {
    let text = String::from_utf8_lossy(&g.bytes);
    assert!(!text.contains(&dev.0), "{what}: the other person's device id is in the reply: {text}");
    assert!(!text.contains(&dev.1), "{what}: the other person's device name is in the reply: {text}");
}

/// The same reply, byte for byte, with the same status.
fn same_reply(a: &Got, b: &Got, what: &str) {
    assert_eq!(a.status, b.status, "{what}: status");
    assert_eq!(String::from_utf8_lossy(&a.bytes), String::from_utf8_lossy(&b.bytes), "{what}: reply differs from the reply for a nobody");
}

#[tokio::test]
async fn a_member_lists_and_removes_their_own_devices() {
    let w = world().await;
    let g = w.ask("GET", "/api/devices", &w.mara, None, None).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let list = g.json.as_array().unwrap();
    assert_eq!(list.len(), 1, "only Mara's own app: {list:?}");
    assert_eq!(list[0]["name"], "s336j Mara laptop");
    assert_eq!(list[0]["id"], w.mara_id.as_str());
    // ?username= naming yourself is the same list.
    let g2 = w.ask("GET", &format!("/api/devices?username={MARA}"), &w.mara, None, None).await;
    same_reply(&g, &g2, "own name in the query");
    let g = w.ask("DELETE", &format!("/api/devices?id={}", w.mara_id), &w.mara, None, None).await;
    assert_eq!((g.status, g.json.clone()), (200, json!({"ok": true})));
    assert!(w.ids(MARA).is_empty(), "Mara's app is gone");
    assert_eq!(w.ids(NELL), vec![w.nell_dev.0.clone()], "Nell's app untouched");
    assert_eq!(w.ids("boss"), vec![w.boss_dev.0.clone()], "the owner's app untouched");
}

#[tokio::test]
async fn a_member_cannot_list_another_persons_devices() {
    let w = world().await;
    // Positive control: the owner's view of Nell's list holds what tells_nothing looks for.
    let g = w.ask("GET", &format!("/api/devices?username={NELL}"), &w.boss, None, None).await;
    let t = String::from_utf8_lossy(&g.bytes).to_string();
    assert!(t.contains(&w.nell_dev.0) && t.contains(&w.nell_dev.1), "{t}");
    for (cookie, bearer, how) in [(w.mara.as_str(), None, "cookie"), ("", Some(w.mara_token.as_str()), "desktop app")] {
        let nobody = w.ask("GET", &format!("/api/devices?username={NOBODY}"), cookie, bearer, None).await;
        assert_eq!(nobody.status, 403, "{how}: {:?}", nobody.json);
        for (other, dev) in [(NELL, &w.nell_dev), ("boss", &w.boss_dev)] {
            let what = format!("{how}: GET ?username={other}");
            let g = w.ask("GET", &format!("/api/devices?username={other}"), cookie, bearer, None).await;
            tells_nothing(&g, dev, &what);
            same_reply(&g, &nobody, &what);
            // In the path: a longer path is not a route.
            let what = format!("{how}: GET devices/<{other}'s id>");
            let no = w.ask("GET", &format!("/api/devices/{NO_ID}"), cookie, bearer, None).await;
            assert_eq!(no.status, 404);
            for p in [format!("/api/devices/{}", dev.0), format!("/api/devices/{other}")] {
                let g = w.ask("GET", &p, cookie, bearer, None).await;
                tells_nothing(&g, dev, &what);
                same_reply(&g, &no, &what);
            }
            // In the body: ignored, the answer is the same as for a nobody in the body.
            let what = format!("{how}: GET with {other} in the body");
            let nb = w.ask("GET", "/api/devices", cookie, bearer, Some(json!({"username": NOBODY, "id": NO_ID}))).await;
            let g = w.ask("GET", "/api/devices", cookie, bearer, Some(json!({"username": other, "id": dev.0}))).await;
            tells_nothing(&g, dev, &what);
            same_reply(&g, &nb, &what);
        }
    }
}

#[tokio::test]
async fn a_member_cannot_remove_another_persons_device() {
    let w = world().await;
    for (cookie, bearer, how) in [(w.mara.as_str(), None, "cookie"), ("", Some(w.mara_token.as_str()), "desktop app")] {
        for (other, dev) in [(NELL, &w.nell_dev), ("boss", &w.boss_dev)] {
            assert_eq!(w.ids(other), vec![dev.0.clone()], "{other}'s app is there before");
            // In the query, as an id (your own list is searched: "no such device").
            let what = format!("{how}: DELETE ?id=<{other}'s id>");
            let no = w.ask("DELETE", &format!("/api/devices?id={NO_ID}"), cookie, bearer, None).await;
            assert_eq!(no.status, 404, "{:?}", no.json);
            let g = w.ask("DELETE", &format!("/api/devices?id={}", dev.0), cookie, bearer, None).await;
            tells_nothing(&g, dev, &what);
            same_reply(&g, &no, &what);
            // In the query, with the person's name.
            let what = format!("{how}: DELETE ?username={other}&id=<id>");
            let no = w.ask("DELETE", &format!("/api/devices?username={NOBODY}&id={NO_ID}"), cookie, bearer, None).await;
            assert_eq!(no.status, 403, "{:?}", no.json);
            let g = w.ask("DELETE", &format!("/api/devices?username={other}&id={}", dev.0), cookie, bearer, None).await;
            tells_nothing(&g, dev, &what);
            same_reply(&g, &no, &what);
            // In the path.
            let what = format!("{how}: DELETE devices/<{other}'s id>");
            let no = w.ask("DELETE", &format!("/api/devices/{NO_ID}"), cookie, bearer, None).await;
            assert_eq!(no.status, 404);
            let g = w.ask("DELETE", &format!("/api/devices/{}", dev.0), cookie, bearer, None).await;
            tells_nothing(&g, dev, &what);
            same_reply(&g, &no, &what);
            // In the body.
            let what = format!("{how}: DELETE with {other}'s name and id in the body");
            let no = w.ask("DELETE", "/api/devices", cookie, bearer, Some(json!({"username": NOBODY, "id": NO_ID}))).await;
            let g = w.ask("DELETE", "/api/devices", cookie, bearer, Some(json!({"username": other, "id": dev.0}))).await;
            tells_nothing(&g, dev, &what);
            same_reply(&g, &no, &what);
            assert_eq!(w.ids(other), vec![dev.0.clone()], "{how}: {other}'s app is still there");
        }
    }
    assert_eq!(w.ids(MARA), vec![w.mara_id.clone()], "Mara's own app untouched by all that");
}

#[tokio::test]
async fn a_desktop_app_removing_itself_removes_only_itself() {
    let w = world().await;
    let g = w.ask("DELETE", "/api/devices?id=this", "", Some(&w.mara_token), Some(json!({"username": NELL, "id": w.nell_dev.0}))).await;
    assert_eq!((g.status, g.json.clone()), (200, json!({"ok": true})));
    assert!(w.ids(MARA).is_empty(), "Mara's app removed itself");
    assert_eq!(w.ids(NELL), vec![w.nell_dev.0.clone()], "Nell's app is still there");
    assert_eq!(w.ids("boss"), vec![w.boss_dev.0.clone()], "the owner's app is still there");
    // A browser session has no app to remove: the "no such device" answer.
    let g = w.ask("DELETE", "/api/devices?id=this", &w.mara, None, None).await;
    let no = w.ask("DELETE", &format!("/api/devices?id={NO_ID}"), &w.mara, None, None).await;
    same_reply(&g, &no, "?id=this from a browser");
}

/// The owner, as main allows today: may list and remove a member's apps with ?username=; without
/// it, their own list is searched (a member's id is "no such device").
#[tokio::test]
async fn the_owner_may_list_and_remove_a_members_devices() {
    let w = world().await;
    let g = w.ask("GET", &format!("/api/devices?username={NELL}"), &w.boss, None, None).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let list = g.json.as_array().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!((list[0]["id"].as_str().unwrap(), list[0]["name"].as_str().unwrap()), (w.nell_dev.0.as_str(), w.nell_dev.1.as_str()));
    // A name nobody has: an empty list (the owner may ask about anyone).
    let g = w.ask("GET", &format!("/api/devices?username={NOBODY}"), &w.boss, None, None).await;
    assert_eq!((g.status, g.json.clone()), (200, json!([])));
    // Without ?username= the owner's own list is searched.
    let g = w.ask("DELETE", &format!("/api/devices?id={}", w.nell_dev.0), &w.boss, None, None).await;
    assert_eq!(g.status, 404, "{:?}", g.json);
    assert_eq!(w.ids(NELL), vec![w.nell_dev.0.clone()]);
    let g = w.ask("DELETE", &format!("/api/devices?username={NELL}&id={}", w.nell_dev.0), &w.boss, None, None).await;
    assert_eq!((g.status, g.json.clone()), (200, json!({"ok": true})));
    assert!(w.ids(NELL).is_empty(), "the owner removed Nell's app");
    assert_eq!(w.ids(MARA), vec![w.mara_id.clone()], "Mara's app untouched");
}

#[tokio::test]
async fn signed_out_nobody_lists_or_removes_any_device() {
    let w = world().await;
    let nell = format!("/api/devices?username={NELL}");
    let del = format!("/api/devices?id={}", w.nell_dev.0);
    let del_named = format!("/api/devices?username={NELL}&id={}", w.nell_dev.0);
    for (m, uri) in [
        ("GET", "/api/devices"),
        ("GET", nell.as_str()),
        ("DELETE", del.as_str()),
        ("DELETE", del_named.as_str()),
        ("DELETE", "/api/devices?id=this"),
    ] {
        for origin in [false, true] {
            let extra: &[(&str, &str)] = if origin { &[SAME] } else { &[] };
            let g = send(&w.app, &fresh_ip(), m, uri, "", extra, vec![]).await;
            assert_eq!(g.status, 401, "{m} {uri}: {:?}", g.json);
            tells_nothing(&g, &w.nell_dev, &format!("signed out {m} {uri}"));
        }
    }
    assert_eq!(w.ids(NELL), vec![w.nell_dev.0.clone()], "Nell's app is still there");
    assert_eq!(w.ids("boss"), vec![w.boss_dev.0.clone()], "the owner's app is still there");
}

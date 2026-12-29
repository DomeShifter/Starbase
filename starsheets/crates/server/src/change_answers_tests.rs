//! Card 349: the pages take a "yes" to a change only as a JSON object or a list (`starbase_design::saved::said_yes`):
//! anything else is a page of a network before the server. So every such answer in every test here is checked.

use axum::body::Body;
use axum::http::Response;
use starbase_design::saved::said_yes;

/// The answer `out` to `method path`, whole again. Not checked: public links (no page of the apps asks them so) and
/// a zip, which the browser saves by itself.
pub(super) async fn checked(method: &str, path: &str, out: Response<Body>) -> Response<Body> {
    let zip = out.headers().get("content-type").is_some_and(|t| t.as_bytes().starts_with(b"application/zip"));
    let api = path.starts_with("/api/") && !path.starts_with("/api/public/");
    if matches!(method, "GET" | "HEAD") || !api || zip || !out.status().is_success() {
        return out;
    }
    let (parts, body) = out.into_parts();
    let body = axum::body::to_bytes(body, usize::MAX).await.expect("a whole answer");
    assert!(said_yes(parts.status.as_u16(), &body), "{method} {path}: the pages would take this for no answer: {:?}", String::from_utf8_lossy(&body));
    Response::from_parts(parts, Body::from(body))
}

#[tokio::test]
#[should_panic(expected = "the pages would take this for no answer")]
async fn s349j_an_empty_yes_to_a_change_is_found() {
    checked("POST", "/api/files/x/star", Response::new(Body::empty())).await;
}

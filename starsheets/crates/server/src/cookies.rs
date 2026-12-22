//! The cookies the server sets and reads: the session, and the one that ties a single sign-on to a browser.

use axum::body::Body;
use axum::http::{HeaderMap, Response, header};
use serde_json::Value;

use crate::{COOKIE, HOST_COOKIE, oidc};

fn session_cookie(value: &str, max_age: u64, secure: bool) -> String {
    if secure {
        format!("{HOST_COOKIE}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict; Secure")
    } else {
        format!("{COOKIE}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict")
    }
}

/// The Set-Cookie lines for a session (the first is the session itself): over HTTPS the old
/// name is cleared too; signing out (`value` empty) clears both names.
pub(crate) fn session_cookies(value: &str, max_age: u64, secure: bool) -> Vec<String> {
    let mut v = vec![session_cookie(value, max_age, secure)];
    if secure {
        v.push(session_cookie("", 0, false));
    } else if value.is_empty() {
        v.push(session_cookie("", 0, true));
    }
    v
}

/// A JSON answer that sets cookies.
pub(crate) fn json_with_cookies(body: Value, cookies: &[String]) -> Response<Body> {
    let mut b = Response::builder().status(200).header(header::CONTENT_TYPE, "application/json").header(header::CACHE_CONTROL, "no-store");
    for c in cookies {
        b = b.header(header::SET_COOKIE, c);
    }
    b.body(Body::from(serde_json::to_vec(&body).unwrap_or_default())).unwrap()
}

pub(crate) fn cookie_reply(value: &str, max_age: u64, body: Value, secure: bool) -> Response<Body> {
    json_with_cookies(body, &session_cookies(value, max_age, secure))
}

/// Sends the browser on to `location` (single sign-on), setting `cookies`.
pub(crate) fn see_other(location: &str, cookies: &[String]) -> Response<Body> {
    // Built without a fallible builder: an address a header can't hold (only visible ASCII can)
    // goes to "/" instead of panicking (safe_next already refuses such addresses).
    let mut r = Response::new(Body::empty());
    *r.status_mut() = axum::http::StatusCode::SEE_OTHER;
    let h = r.headers_mut();
    h.insert(header::LOCATION, header::HeaderValue::from_str(location).unwrap_or(header::HeaderValue::from_static("/")));
    h.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    for c in cookies {
        if let Ok(v) = header::HeaderValue::from_str(c) {
            h.append(header::SET_COOKIE, v);
        }
    }
    r
}

/// The cookie that ties a sign-in at the identity provider to this browser. SameSite=Lax: the
/// provider sends the browser back from its own site, and a Strict cookie wouldn't come along.
/// Over HTTPS it has the `__Host-` prefix, so a sibling subdomain can't plant its own (which
/// would sign this browser in as someone else).
pub(crate) fn oidc_cookie(value: &str, max_age: u64, secure: bool) -> String {
    if secure {
        format!("{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax; Secure", oidc::HOST_COOKIE)
    } else {
        format!("{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax", oidc::COOKIE)
    }
}

pub(crate) fn named_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).collect::<Vec<_>>().join(";");
    cookies.split(';').find_map(|part| {
        let (n, value) = part.trim().split_once('=')?;
        (n == name && !value.is_empty()).then(|| value.to_string())
    })
}

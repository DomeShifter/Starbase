//! The answers the server writes: JSON, errors and files, and reading a field of a JSON request.

use std::time::Duration;

use axum::body::Body;
use axum::http::{Response, header};
use serde_json::{Value, json};

use crate::store::{Bad, Reply};

/// The wait after a wrong password or code, to slow down guessing.
#[cfg(not(test))]
const WRONG_WAIT: Duration = Duration::from_millis(1500);
#[cfg(test)]
const WRONG_WAIT: Duration = Duration::from_millis(10);

/// JSON text with every non-ASCII character escaped, so it can go in an HTTP header
/// (what Python's json.dumps does by default).
pub(crate) fn json_ascii(s: &str) -> String {
    ascii(&serde_json::to_string(s).unwrap_or_default())
}

/// The same for text that is JSON already.
pub(crate) fn ascii(json: &str) -> String {
    let mut out = String::new();
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

pub(crate) fn send_json(v: &Value, code: u16) -> Response<Body> {
    send_json_bytes(serde_json::to_vec(v).unwrap_or_default(), code)
}

/// JSON already written out (e.g. with kept text put in as it is).
pub(crate) fn send_json_bytes(body: impl Into<axum::body::Bytes>, code: u16) -> Response<Body> {
    json_reply(code).body(Body::from(body.into())).unwrap()
}

/// JSON written out in pieces, sent one after another without being joined into one buffer
/// (card 364 slice 5: a kept, shared list text is never copied per request).
pub(crate) fn send_json_parts(parts: Vec<axum::body::Bytes>, code: u16) -> Response<Body> {
    let len: usize = parts.iter().map(|p| p.len()).sum();
    let stream = futures_util::stream::iter(parts.into_iter().map(Ok::<_, std::io::Error>));
    json_reply(code).header(header::CONTENT_LENGTH, len).body(Body::from_stream(stream)).unwrap()
}

/// The head every JSON reply has.
fn json_reply(code: u16) -> axum::http::response::Builder {
    Response::builder().status(code).header(header::CONTENT_TYPE, "application/json; charset=utf-8").header(header::CACHE_CONTROL, "no-store")
}

pub(crate) fn error(code: u16, msg: &str) -> Response<Body> {
    send_json(&json!({"error": msg}), code)
}

/// Card 518: said when nobody can tell whether a sign-in is right.
pub(crate) const NO_SIGN_INS: &str = "Starbase can't check sign-ins right now. Try again in a moment. If this stays, look in the server's log.";
/// Card 518: said when what was asked for can't be looked up.
pub(crate) const NO_RECORDS: &str =
    "Starbase can't read its records right now. Your files are safe. Try again in a moment. If this stays, look in the server's log.";

/// Card 518: the answer when a record can't be read just now: 503, and never a guess at what is in it.
pub(crate) fn unread(why: &str) -> Response<Body> {
    let mut r = send_json(&json!({ "error": why, "unread": true }), 503);
    r.headers_mut().insert(header::RETRY_AFTER, header::HeaderValue::from_static("5"));
    r
}

/// Why a change was refused: [`unread`] when the records couldn't be read, else `code`.
pub(crate) fn refused(code: u16, why: &str) -> Response<Body> {
    if code == 503 || why == crate::store::failed_reads::NOT_SAVED { unread(why) } else { error(code, why) }
}

pub(crate) fn reply(r: Result<Reply, Bad>) -> Response<Body> {
    match r {
        Ok(Reply::Json(v, code)) => send_json(&v, code),
        Ok(Reply::List(list, code)) => send_json_bytes(list.to_bytes(), code),
        Ok(Reply::File { data, name, version, folder, modified }) => {
            let mut b = Response::builder()
                .status(200)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-File-Name", json_ascii(&name))
                .header("X-Folder", json_ascii(&folder))
                .header("X-Modified", modified.to_string());
            if !version.is_empty() {
                b = b.header(header::ETAG, version);
            }
            // The apps read files with fetch(); a browser sent here directly saves the file
            // rather than showing it.
            b.header(header::CONTENT_DISPOSITION, "attachment").body(Body::from(data)).unwrap()
        }
        Err(e) => error(e.code, &e.msg),
    }
}

pub(crate) fn too_many() -> Response<Body> {
    error(429, "Too many tries. Wait a few minutes, then try again.")
}

pub(crate) fn field(body: &Value, key: &str) -> String {
    body.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

pub(crate) fn opt_field(body: &Value, key: &str) -> Option<String> {
    body.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Waits a moment after a wrong password or code (slows down guessing), then says so.
pub(crate) async fn wrong(code: u16, why: &str) -> Response<Body> {
    tokio::time::sleep(WRONG_WAIT).await;
    error(code, why)
}

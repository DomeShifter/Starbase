//! Gzip for the server's own big text replies (card 202). The full Photos list of an
//! 18,000-picture library is ~7 MB of JSON; compressed it is a small fraction of that, so the
//! first load is quick on a slow connection, with or without a compressing proxy in front.
//!
//! Only JSON and text are compressed, never pictures, video, downloads, zips or a byte range:
//! a compressed range reply would break video seeking, and those bytes don't shrink anyway.
//! The app's own files (wasm, js) already come pre-compressed from the release build
//! (serve_site picks the .br/.gz copy), and a reply that is already encoded is left alone.

use axum::http::{Extensions, HeaderMap, StatusCode, Version, header};
use tower_http::compression::predicate::{Predicate, SizeAbove};
use tower_http::compression::{CompressionLayer, CompressionLevel};

/// Replies smaller than this go as they are: the saving would be a few bytes.
pub(crate) const MIN_SIZE: u16 = 1024;

/// Whether a reply of this kind may be compressed (the size check is separate).
pub(crate) fn compressible(status: StatusCode, _: Version, headers: &HeaderMap, _: &Extensions) -> bool {
    // Byte ranges (206 and anything carrying Content-Range or offering ranges) stay as they are,
    // so a video can seek; a reply that is already encoded (the .br/.gz app files) too.
    if status == StatusCode::PARTIAL_CONTENT
        || headers.contains_key(header::CONTENT_RANGE)
        || headers.contains_key(header::ACCEPT_RANGES)
        || headers.contains_key(header::CONTENT_ENCODING)
    {
        return false;
    }
    let kind = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let kind = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if kind == "text/event-stream" {
        return false;
    }
    kind == "application/json"
        || kind.starts_with("text/")
        || kind == "application/javascript"
        || kind == "application/xml"
        || kind == "image/svg+xml"
}

/// The layer the router wears: gzip only, at a fast level (4: most of the size win for a small
/// part of the CPU of the default levels). Brotli was measured on the 18,000-picture list and
/// left out: 991 KB against gzip's 1,119 KB (11% smaller) but 3.2 s against 1.8 s per reply.
pub(crate) fn layer() -> CompressionLayer<impl Predicate> {
    CompressionLayer::new()
        .quality(CompressionLevel::Precise(4))
        .compress_when(SizeAbove::new(MIN_SIZE).and(compressible as fn(StatusCode, Version, &HeaderMap, &Extensions) -> bool))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{owned, send};
    use std::io::Read;

    fn kind(t: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::CONTENT_TYPE, t.parse().unwrap());
        h
    }

    #[test]
    fn only_json_and_text_are_compressible() {
        let ok = |status: u16, h: &HeaderMap| compressible(StatusCode::from_u16(status).unwrap(), Version::HTTP_11, h, &Extensions::new());
        for t in ["application/json; charset=utf-8", "text/html", "text/plain; charset=utf-8", "text/css", "image/svg+xml", "application/javascript"]
        {
            assert!(ok(200, &kind(t)), "{t}");
        }
        for t in [
            "image/jpeg",
            "image/png",
            "video/mp4",
            "application/octet-stream",
            "application/zip",
            "application/wasm",
            "text/event-stream",
            "application/pdf",
        ] {
            assert!(!ok(200, &kind(t)), "{t}");
        }
        assert!(!ok(206, &kind("application/json")));
        let mut ranged = kind("text/plain");
        ranged.insert(header::CONTENT_RANGE, "bytes 0-9/100".parse().unwrap());
        assert!(!ok(200, &ranged));
        let mut offers = kind("text/plain");
        offers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
        assert!(!ok(200, &offers));
        let mut encoded = kind("application/javascript");
        encoded.insert(header::CONTENT_ENCODING, "br".parse().unwrap());
        assert!(!ok(200, &encoded));
    }

    #[tokio::test]
    async fn a_big_json_reply_is_gzipped_and_pictures_and_ranges_are_not() {
        let (app, ip, boss) = owned().await;
        // Enough files that the Drive list is well over the size limit.
        for i in 0..60 {
            let name = format!("/api/files?name=a%20fairly%20long%20file%20name%20number%20{i}.txt&as_is=1");
            assert_eq!(send(&app, &ip, "POST", &name, &boss, &[], format!("text {i}").into_bytes()).await.status, 201);
        }
        let plain = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
        assert_eq!(plain.status, 200);
        assert!(plain.headers.get(header::CONTENT_ENCODING).is_none(), "no Accept-Encoding: as it is");
        assert!(plain.bytes.len() > 4 * MIN_SIZE as usize, "{}", plain.bytes.len());
        let gz = send(&app, &ip, "GET", "/api/files", &boss, &[("accept-encoding", "gzip")], vec![]).await;
        assert_eq!((gz.status, gz.headers[header::CONTENT_ENCODING].to_str().unwrap()), (200, "gzip"));
        assert!(gz.bytes.len() < plain.bytes.len() / 2, "{} vs {}", gz.bytes.len(), plain.bytes.len());
        let mut back = Vec::new();
        flate2::read::GzDecoder::new(gz.bytes.as_slice()).read_to_end(&mut back).unwrap();
        let a: serde_json::Value = serde_json::from_slice(&back).unwrap();
        // The list carries times that can't change between the two calls; compare it whole.
        assert_eq!(a, plain.json);
        // Browsers offer br first; the reply is still gzip (brotli is not built in).
        let br = send(&app, &ip, "GET", "/api/files", &boss, &[("accept-encoding", "br, gzip")], vec![]).await;
        assert_eq!(br.headers[header::CONTENT_ENCODING], "gzip");
        let only_br = send(&app, &ip, "GET", "/api/files", &boss, &[("accept-encoding", "br")], vec![]).await;
        assert!(only_br.headers.get(header::CONTENT_ENCODING).is_none());

        // A picture: its bytes as they are, whole and as a byte range (video seeking).
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(std::iter::repeat_n(b'a', 8 * MIN_SIZE as usize));
        let g = send(&app, &ip, "POST", "/api/files?name=big.png&as_is=1", &boss, &[], png.clone()).await;
        let id = g.json["id"].as_str().unwrap().to_string();
        let ae = ("accept-encoding", "gzip, br");
        for uri in [format!("/api/files/{id}"), format!("/api/files/{id}/raw")] {
            let g = send(&app, &ip, "GET", &uri, &boss, &[ae], vec![]).await;
            assert_eq!((g.status, g.bytes.as_slice()), (200, png.as_slice()), "{uri}");
            assert!(g.headers.get(header::CONTENT_ENCODING).is_none(), "{uri}");
        }
        let g = send(&app, &ip, "GET", &format!("/api/files/{id}/raw"), &boss, &[ae, ("range", "bytes=10-2000")], vec![]).await;
        assert_eq!((g.status, g.bytes.as_slice()), (206, &png[10..2001]));
        assert!(g.headers.get(header::CONTENT_ENCODING).is_none());
    }

    /// The app's own files (index.html, the .js) are streamed from disk; through the compression
    /// layer they must arrive whole (a bare stream used to panic when polled after its end, so
    /// the page got a cut-off .js and never started). Pre-compressed copies pass as they are.
    #[tokio::test]
    async fn the_apps_own_files_come_through_gzip_whole() {
        use tower::ServiceExt;
        let dir = std::env::temp_dir().join(format!("sb-c202-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let js: Vec<u8> = (0..300_000u32).flat_map(|i| format!("var a{i}={};\n", i % 97).into_bytes()).collect();
        std::fs::write(dir.join("app-0123456789abcdef.js"), &js).unwrap();
        std::fs::write(dir.join("index.html"), "<html>".repeat(2000)).unwrap();
        std::fs::write(dir.join("pre.js"), "x".repeat(5000)).unwrap();
        std::fs::write(dir.join("pre.js.gz"), b"already-gzipped-bytes").unwrap();
        let site = dir.clone();
        let svc = tower::ServiceBuilder::new().layer(layer()).service(tower::service_fn(move |req: axum::http::Request<axum::body::Body>| {
            let site = site.clone();
            async move { Ok::<_, std::convert::Infallible>(crate::serve_site(&site, req.uri().path(), None, req.headers()).await) }
        }));
        for (path, want) in [("/app-0123456789abcdef.js", js.clone()), ("/", "<html>".repeat(2000).into_bytes())] {
            let req = axum::http::Request::get(path).header(header::ACCEPT_ENCODING, "gzip, br").body(axum::body::Body::empty()).unwrap();
            let r = svc.clone().oneshot(req).await.unwrap();
            assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip", "{path}");
            let wire = axum::body::to_bytes(axum::body::Body::new(r.into_body()), 1 << 26).await.unwrap();
            let mut back = Vec::new();
            flate2::read::GzDecoder::new(wire.as_ref()).read_to_end(&mut back).unwrap();
            assert_eq!(back.len(), want.len(), "{path}");
            assert!(back == want, "{path}");
        }
        let req = axum::http::Request::get("/pre.js").header(header::ACCEPT_ENCODING, "gzip").body(axum::body::Body::empty()).unwrap();
        let r = svc.clone().oneshot(req).await.unwrap();
        assert_eq!(r.headers()[header::CONTENT_ENCODING], "gzip");
        assert_eq!(
            axum::body::to_bytes(axum::body::Body::new(r.into_body()), 1 << 20).await.unwrap().as_ref(),
            b"already-gzipped-bytes",
            "not gzipped twice"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

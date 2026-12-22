//! The web app's own files (SITE): pages, scripts, fonts and dictionaries, with their caching and
//! the ready-made compressed copies.

use std::path::{Component, Path, PathBuf};

use axum::body::Body;
use axum::http::{HeaderMap, Response, header};

use crate::error;

fn is_hashed(name: &str) -> bool {
    let b = name.as_bytes();
    (0..b.len()).any(|i| {
        b[i] == b'-'
            && b.len() > i + 17
            && b[i + 1..i + 17].iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
            && matches!(b[i + 17], b'.' | b'_')
    })
}

/// The 16-hex-digit hash segment of a versioned dictionary URL.
fn is_spell_hash(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// The app page of a public link's viewer (`?view=public`, card 355 S3a): the browser sends no
/// request to another site (a tracking picture in a shared file, a stray fetch), so the link,
/// which the page holds, goes nowhere else. No `script-src`/`default-src`: the app's WebAssembly
/// and inline start-up script keep working.
const PUBLIC_VIEWER_CSP: &str = "connect-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; frame-src 'none'; form-action 'none'; frame-ancestors 'none'; base-uri 'self'";

pub(crate) async fn serve_site(site: &Path, path: &str, query: Option<&str>, headers: &HeaderMap) -> Response<Body> {
    let mut rel = PathBuf::new();
    let mut escapes = false;
    // `/spell/<hash>/<lang>/...`: the dictionary files under a URL with the build's hash in it,
    // kept by the browser for good. The hash is dropped here; the plain `/spell/<lang>/...` still works.
    let mut versioned = false;
    for (i, c) in Path::new(path.trim_start_matches('/')).components().enumerate() {
        match c {
            Component::Normal(p) if i == 1 && rel.as_os_str() == "spell" && is_spell_hash(&p.to_string_lossy()) => versioned = true,
            Component::Normal(p) => rel.push(p),
            Component::ParentDir => escapes = true,
            _ => {}
        }
    }
    if rel.as_os_str().is_empty() {
        rel.push("index.html");
    }
    let mut full = site.join(&rel);
    // A folder with its own page (StarDocs in docs/) serves that page.
    if !escapes && full.is_dir() && full.join("index.html").is_file() {
        // `/docs` → `docs/`: the page's files are relative to its folder. The redirect is
        // relative too, so a proxy serving everything under a path of its own still works.
        if !path.ends_with('/') {
            let name = rel.file_name().unwrap_or_default().to_string_lossy();
            let to = format!("{name}/{}", query.map(|q| format!("?{q}")).unwrap_or_default());
            return Response::builder().status(308).header(header::LOCATION, to).body(Body::empty()).unwrap();
        }
        full = full.join("index.html");
    }
    if escapes || !full.is_file() {
        let base = rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if base.contains('.') {
            return error(404, "not found");
        }
        full = site.join("index.html");
        if !full.is_file() {
            return error(404, "not found");
        }
    }
    let name = full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = match full.extension().and_then(|e| e.to_str()) {
        Some("wasm") => "application/wasm".to_string(),
        Some("ttf") => "font/ttf".to_string(),
        Some("otf") => "font/otf".to_string(),
        Some("woff2") => "font/woff2".to_string(),
        _ => mime_guess::from_path(&full).first_or_octet_stream().to_string(),
    };
    // Pre-compressed copies sit next to the file (release workflow): brotli first, then gzip.
    let accepted = accepted_encodings(headers);
    let mut served = full.clone();
    let mut encoding = None;
    for (token, ext) in [("br", "br"), ("gzip", "gz")] {
        let cand = PathBuf::from(format!("{}.{ext}", full.display()));
        if accepted.iter().any(|a| a == token) && cand.is_file() {
            served = cand;
            encoding = Some(token);
            break;
        }
    }
    let Ok(file) = tokio::fs::File::open(&served).await else {
        return error(404, "not found");
    };
    let Ok(meta) = file.metadata().await else {
        return error(404, "not found");
    };
    let mut b = Response::builder().status(200).header(header::CONTENT_TYPE, kind).header("X-Content-Type-Options", "nosniff");
    b = b.header(header::VARY, "Accept-Encoding");
    if let Some(e) = encoding {
        b = b.header(header::CONTENT_ENCODING, e);
    }
    if query == Some("view=public") {
        b = b.header(header::CONTENT_SECURITY_POLICY, PUBLIC_VIEWER_CSP);
    }
    if name == "index.html" || name == "build.json" {
        b = b.header(header::CACHE_CONTROL, "no-cache");
    } else if versioned || is_hashed(&name) {
        b = b.header(header::CACHE_CONTROL, "public, max-age=31536000, immutable");
    } else {
        // Fonts and other files without a hash in the name: kept by the browser but checked
        // on every use (ETag, a 304 costs a few bytes), so an update is never stale.
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
        let tag = format!("\"{:x}-{:x}-{}\"", meta.len(), mtime, encoding.unwrap_or("id"));
        if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|t| t.trim() == tag)) {
            return Response::builder()
                .status(304)
                .header(header::ETAG, tag)
                .header(header::CACHE_CONTROL, "no-cache")
                .header(header::VARY, "Accept-Encoding")
                .body(Body::empty())
                .unwrap();
        }
        b = b.header(header::ETAG, tag).header(header::CACHE_CONTROL, "no-cache");
    }
    // Streamed from disk in 64 KiB pieces, never the whole file in memory.
    let stream = futures_util::stream::unfold(file, |mut f| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 64 * 1024];
        match f.read(&mut buf).await {
            Ok(0) | Err(_) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), f))
            }
        }
    });
    // fuse(): the compression layer polls the body once more after its end, and a bare unfold
    // panics then (the app's own .js/.html came out cut short, so the page never started: card 202).
    b.header(header::CONTENT_LENGTH, meta.len()).body(Body::from_stream(futures_util::StreamExt::fuse(stream))).unwrap()
}

/// The content codings a request accepts (`gzip, br;q=0.5`; a coding with q=0 is refused).
fn accepted_encodings(headers: &HeaderMap) -> Vec<String> {
    let v = headers.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).unwrap_or("");
    v.split(',')
        .filter_map(|part| {
            let mut it = part.split(';');
            let name = it.next()?.trim().to_ascii_lowercase();
            let refused = it.any(|p| p.trim().strip_prefix("q=").is_some_and(|q| q.trim().parse::<f32>().is_ok_and(|q| q <= 0.0)));
            (!name.is_empty() && !refused).then_some(name)
        })
        .collect()
}

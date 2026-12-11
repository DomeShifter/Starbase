//! Tags and cover of sound files (card #30, step 5 of the media plan; the music bar uses them).
//!
//! - `GET /api/files/ID/tags` answers `{"title", "artist", "album", "track", "length", "has_cover"}`.
//!   Text fields are strings or null; `track` is the track number (a whole number) or null;
//!   `length` is seconds or null. Files without tags answer all null (the page falls back to the
//!   file name). Only sound files (mp3, m4a, flac, ogg, oga, opus, wav, aac): others get 415.
//! - `GET /api/files/ID/cover` is the picture stored inside the file as a PNG of at most 256 px
//!   (404 when there is none).
//!
//! Both read the file with FFprobe/FFmpeg exactly as video posters and prepared copies do (open
//! file descriptors, no network or paths, memory/time caps, lowest priority, one at a time), and
//! are kept per file version in the server's data folder, never in a Drive. Who may: anyone who
//! may view the file, checked on every request, including for a kept answer.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Mutex;

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use crate::store::Store;
use crate::{Shared, auth, blocking, error, send_json, sharing};

const TAG: &str = "a1";
/// Longest text kept for a tag; the rest is cut.
const MAX_TEXT: usize = 300;

/// One at a time, so a folder of songs can't start a crowd of FFmpeg processes.
static ONE: Mutex<()> = Mutex::new(());

/// Whether `name` is a sound file this module reads.
pub fn is_audio_name(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "mp3" | "m4a" | "flac" | "ogg" | "oga" | "opus" | "wav" | "aac")
}

/// A tag value from the format's tags, else the first audio stream's (Ogg/Opus keep them there);
/// names match in any case.
fn tag(v: &Value, key: &str) -> Option<String> {
    let find = |t: &Value| {
        t.as_object()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .and_then(|(_, x)| x.as_str())
            .map(|x| x.trim().chars().take(MAX_TEXT).collect::<String>())
    };
    let from_stream = || v["streams"].as_array()?.iter().find_map(|s| find(&s["tags"]));
    find(&v["format"]["tags"]).filter(|t| !t.is_empty()).or_else(|| from_stream().filter(|t| !t.is_empty()))
}

/// Reads ffprobe's answer: the kept form (without `has_cover`).
pub fn parse_tags(v: &Value) -> Value {
    let length = v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).filter(|d| d.is_finite() && *d >= 0.0);
    // "3" or "3/12": the part before the slash.
    let track = tag(v, "track").and_then(|t| t.split('/').next().and_then(|n| n.trim().parse::<u32>().ok()));
    json!({"title": tag(v, "title"), "artist": tag(v, "artist"), "album": tag(v, "album"), "track": track, "length": length})
}

fn dir(store: &Store) -> PathBuf {
    store.meta().join("audiotags")
}

fn stamp(version: &str) -> String {
    format!("{TAG}/{version}")
}

/// The kept answer for `id` at `version`.
fn kept(store: &Store, id: &str, version: &str) -> Option<Value> {
    let d = dir(store);
    (std::fs::read_to_string(d.join(format!("{id}.ver"))).ok()?.trim() == stamp(version))
        .then(|| serde_json::from_slice(&std::fs::read(d.join(format!("{id}.json"))).ok()?).ok())
        .flatten()
}

fn keep(store: &Store, id: &str, version: &str, tags: &Value, cover: Option<&[u8]>) -> std::io::Result<()> {
    let d = dir(store);
    std::fs::create_dir_all(&d)?;
    // Version last: a half-written answer is never taken for a kept one.
    let _ = std::fs::remove_file(d.join(format!("{id}.ver")));
    let _ = std::fs::remove_file(d.join(format!("{id}.png")));
    if let Some(png) = cover {
        std::fs::write(d.join(format!("{id}.png")), png)?;
    }
    std::fs::write(d.join(format!("{id}.json")), serde_json::to_vec(tags)?)?;
    std::fs::write(d.join(format!("{id}.ver")), stamp(version))
}

/// The tags (with `has_cover`) of `id`, read now if not kept for this version.
fn load(store: &Store, id: &str, path: &str, version: &str) -> Result<Value, String> {
    if let Some(t) = kept(store, id, version) {
        return Ok(t);
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = kept(store, id, version) {
        return Ok(t);
    }
    let open = || {
        let file = store.open_safe(path).ok_or("no such file")?;
        if file.metadata().ok().is_none_or(|m| Store::file_version(&m) != version) {
            return Err("file changed".to_string());
        }
        Ok::<File, String>(file)
    };
    let mut tags = parse_tags(&crate::playable::ffprobe_json(open()?)?);
    let cover = crate::photos::video::extract_cover(open()?).ok();
    tags["has_cover"] = json!(cover.is_some());
    if store.safe_file(path).and_then(|p| store.version_of(&p).ok()).as_deref() != Some(version) {
        return Err("file changed".into());
    }
    let _ = keep(store, id, version, &tags, cover.as_deref());
    Ok(tags)
}

/// The file `id` for `me` (who must be able to view it): (path, version, id).
async fn find(app: &Shared, me: Option<auth::User>, id: String) -> Result<(String, String), Response<Body>> {
    blocking(app, move |a| {
        let acc = sharing::Access::new(&a.store, a.auth, me.as_ref());
        if acc.file_role(&id) < sharing::Role::View {
            return Err(error(403, "You don't have access to that."));
        }
        let path = sharing::Access::path_for(&a.store, a.auth, me.as_ref(), &id).ok_or_else(|| error(404, "no such file"))?;
        let full = a.store.safe_file(&path).ok_or_else(|| error(404, "no such file"))?;
        let version = a.store.version_of(&full).map_err(|_| error(404, "no such file"))?;
        if !is_audio_name(&crate::store::base_of(&path)) {
            return Err(error(415, "Only sound files have tags."));
        }
        Ok((path, version))
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")))
}

/// GET /api/files/ID/tags.
pub async fn tags(app: &Shared, me: Option<auth::User>, id: String) -> Response<Body> {
    let (path, version) = match find(app, me, id.clone()).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let app = app.clone();
    let id_for_log = id.clone();
    match crate::lockstat::spawn_blocking(move || load(&app.store, &id, &path, &version)).await {
        Ok(Ok(t)) => send_json(&t, 200),
        Ok(Err(e)) => {
            eprintln!("audiotags: {id_for_log}: {e}");
            error(422, "This sound file can't be read.")
        }
        Err(_) => error(500, "server error"),
    }
}

/// GET /api/files/ID/cover.
pub async fn cover(app: &Shared, me: Option<auth::User>, id: String) -> Response<Body> {
    let (path, version) = match find(app, me, id.clone()).await {
        Ok(f) => f,
        Err(r) => return r,
    };
    let app = app.clone();
    let got = crate::lockstat::spawn_blocking(move || {
        let t = load(&app.store, &id, &path, &version)?;
        if t["has_cover"] != json!(true) {
            return Ok(None);
        }
        std::fs::read(dir(&app.store).join(format!("{id}.png"))).map(Some).map_err(|e| e.to_string())
    })
    .await;
    match got {
        Ok(Ok(Some(png))) => Response::builder()
            .status(200)
            .header("content-type", "image/png")
            .header("cache-control", "private, no-cache")
            .header("x-content-type-options", "nosniff")
            .body(Body::from(png))
            .unwrap_or_default(),
        Ok(Ok(None)) => error(404, "This file has no cover."),
        _ => error(422, "This sound file can't be read."),
    }
}

#[cfg(test)]
#[path = "audiotags_tests.rs"]
mod tests;

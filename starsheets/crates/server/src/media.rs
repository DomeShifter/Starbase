//! Drive's per-file pictures: the tile (`thumb`), the viewer's picture and the one StarDocs sends;
//! and adding the sheets of another spreadsheet to a file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Response, header};
use serde_json::json;

use crate::store::Bad;
use crate::{App, Shared, auth, blocking, error, no_picture, old_previews, photos, send_json, sharing, store, thumbs};

/// POST /api/files/ID/add-sheets: copies the sheets of the spreadsheet in the body (?name= gives
/// its type) to the end of file ID, through its live room. Needs edit rights on ID.
pub(crate) async fn add_sheets(app: &Shared, me: Option<auth::User>, file: String, q: &HashMap<String, String>, body: Bytes) -> Response<Body> {
    let (app2, f2, me2) = (app.clone(), file.clone(), me.clone());
    let (role, path) = blocking(app, move |a| {
        (sharing::file_role(&a.store, a.auth, me2.as_ref(), &f2), sharing::Access::path_for(&a.store, a.auth, me2.as_ref(), &f2).unwrap_or_default())
    })
    .await
    .unwrap_or_default();
    // Card 356 S2: the role first (no access answers like a made-up file), then the file type.
    if role == sharing::Role::None {
        return error(404, "no such file");
    }
    if role < sharing::Role::Edit {
        return error(403, "You can only view that spreadsheet.");
    }
    // A .csv (or other one-sheet type) can't hold another tab.
    if !matches!(path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref(), Some("xlsx" | "xlsm" | "ods")) {
        return error(400, "That file can only hold one sheet (it's a .csv or similar). Pick an .xlsx spreadsheet, or copy to a new spreadsheet.");
    }
    let name = q.get("name").cloned().unwrap_or_else(|| "sheet.xlsx".into());
    let by = me.map(|u| u.username).unwrap_or_default();
    let r = crate::lockstat::spawn_blocking(move || app2.rooms.add_sheets(&app2, &file, name, body.to_vec(), by)).await;
    match r {
        Ok(Ok(names)) => send_json(&json!({ "ok": true, "sheets": names }), 200),
        Ok(Err(why)) => error(400, &why),
        Err(_) => error(500, "server error"),
    }
}

/// Card 312 S3: one Drive tile drawing at a time per file version (server folder, id, version):
/// twenty tiles asked for at once make one picture, the rest wait for it here (never on the
/// store lock) and then find it kept. The entry goes when the last one waiting is done.
fn one_drawing<T>(root: &Path, id: &str, version: &str, f: impl FnOnce() -> T) -> T {
    type Turns = std::sync::Mutex<HashMap<(PathBuf, String, String), Arc<std::sync::Mutex<()>>>>;
    static TURNS: LazyLock<Turns> = LazyLock::new(Default::default);
    let key = (root.to_path_buf(), id.to_string(), version.to_string());
    let turn = TURNS.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default().clone();
    let out = {
        let _mine = turn.lock().unwrap_or_else(|e| e.into_inner());
        f()
    };
    // Turns are cloned and let go only under the table's lock, so the count is exact here:
    // ours and the table's means nobody else is waiting for this one.
    let mut all = TURNS.lock().unwrap_or_else(|e| e.into_inner());
    if Arc::strong_count(&turn) == 2 {
        all.remove(&key);
    }
    drop(turn);
    drop(all);
    out
}

/// Tests (card 312 S3): how many Drive tiles were drawn per file id.
#[cfg(test)]
pub(crate) static TILE_DRAWS: LazyLock<std::sync::Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

/// Which preview picture was asked for.
#[derive(Clone)]
struct Want {
    dark: bool,
    /// Only the picture of this version.
    exact: Option<String>,
}

/// GET /api/files/ID/thumb: the file's preview picture (thumbs.rs), drawn if there isn't one for
/// this version yet (a document's is the one StarDocs sent, if it shows this version). Outside the store lock while drawing. 404: no picture (the app shows an icon).
/// `?dark=1`: a document's dark picture when StarDocs sent one (dark paper, light text, its
/// pictures untouched: card 258), else the light one.
/// No dark one of this version: made from the light one if the document has no pictures (old_previews.rs).
/// `?exact=1&version=V`: only the picture of that look and of version V, while V is the current
/// one; 404 otherwise. Drive repaints the light and the dark one together (card 638), so neither may
/// be another version's or the other look's.
pub(crate) async fn thumb(app: &Shared, me: Option<auth::User>, file: String, headers: &HeaderMap, q: &HashMap<String, String>) -> Response<Body> {
    let on = |name: &str| q.get(name).is_some_and(|v| v == "1");
    let want = Want { dark: on("dark"), exact: on("exact").then(|| q.get("version").cloned().unwrap_or_default()) };
    /// Draws one picture (run on a blocking thread).
    type DrawJob = Box<dyn FnOnce(&App) -> Result<Vec<u8>, String> + Send>;
    enum Got {
        Have(Vec<u8>, String),
        Draw(String, PathBuf, String),
        Photo(String, String),
        Video(String, String),
        Pdf(String, String),
        /// A document with only this light picture of this version, and a dark one asked for.
        Turn {
            path: String,
            light: Vec<u8>,
            version: String,
        },
    }
    // Card 312 S3: who may see it is judged on the kept view (`Access::cached`, built again the
    // moment a share, account, mount or settings file changes) and the file is read WITHOUT the
    // store lock, so Drive tiles never wait behind a walk or a save. `None`: the view doesn't
    // have the file where it is now (moved by hand a moment ago): the old way, under the lock.
    let exact = want.exact.is_some();
    let (a, me2, f2, want2) = (app.clone(), me.clone(), file.clone(), want.clone());
    let quick = crate::lockstat::spawn_blocking(move || -> Option<Result<Got, Response<Body>>> {
        let acc = sharing::Access::cached(&a.store, a.auth, me2.as_ref(), false);
        if acc.file_role(&f2) < sharing::Role::View {
            return Some(Err(error(403, "You don't have access to that.")));
        }
        let path = acc.file_paths.get(&f2).cloned()?;
        if a.auth && sharing::in_a_drive(&a.store, &path) && acc.folder_role(&path) == sharing::Role::None {
            return Some(Err(error(404, "no such file")));
        }
        a.store.safe_file(&path)?;
        Some(look(&a, &f2, path, &want2))
    })
    .await;
    let got = match quick {
        Ok(Some(got)) => got,
        Ok(None) => {
            let f2 = file.clone();
            blocking(app, move |app| -> Result<Got, Response<Body>> {
                if sharing::file_role(&app.store, app.auth, me.as_ref(), &f2) < sharing::Role::View {
                    return Err(error(403, "You don't have access to that."));
                }
                let path = sharing::Access::path_for(&app.store, app.auth, me.as_ref(), &f2).ok_or_else(|| error(404, "no such file"))?;
                look(app, &f2, path, &want)
            })
            .await
            .unwrap_or_else(|| Err(error(500, "server error")))
        }
        Err(_) => Err(error(500, "server error")),
    };
    /// What there is to show for `path` (id `f2`): a kept picture, or what to draw it from.
    fn look(app: &App, f2: &str, path: String, want: &Want) -> Result<Got, Response<Body>> {
        let dark = want.dark;
        let full = app.store.full(&path);
        let version = app.store.version_of(&full).map_err(|_| error(404, "no such file"))?;
        if let Some(only) = &want.exact {
            let png = (*only == version).then(|| thumbs::cached_look(&app.store, f2, &version, dark)).flatten();
            let light = (dark && png.is_none() && *only == version && old_previews::can(&path)).then(|| thumbs::cached(&app.store, f2, &version));
            if let Some(light) = light.flatten() {
                return Ok(Got::Turn { path, light, version });
            }
            // Read without the store's lock: still this version afterwards, so no newer picture was let in.
            let still = png.filter(|_| app.store.version_of(&full).is_ok_and(|v| v == version));
            let tag = if dark { format!("{version}/dark") } else { version };
            return still.map(|png| Got::Have(png, tag)).ok_or_else(|| error(404, "no picture of this version"));
        }
        let media = photos::media_of(&path);
        if media.is_some_and(|(kind, _)| photos::video::is_video(kind)) {
            return Ok(Got::Video(path, version));
        }
        if let Some(png) = dark.then(|| thumbs::cached_look(&app.store, f2, &version, true)).flatten() {
            return Ok(Got::Have(png, format!("{version}/dark")));
        }
        if let Some(png) = thumbs::cached(&app.store, f2, &version) {
            if dark && old_previews::can(&path) {
                return Ok(Got::Turn { path, light: png, version });
            }
            return Ok(Got::Have(png, version));
        }
        // Photos use their thumbnail as a tile. PDFs show the top of page 1.
        if media.is_some_and(|(_, thumbs)| thumbs) {
            return Ok(Got::Photo(path, version));
        }
        if path.to_ascii_lowercase().ends_with(".pdf") {
            let m = std::fs::metadata(&full).ok().filter(|m| m.len() <= thumbs::MAX_PDF).ok_or_else(|| error(404, "too big for a picture"))?;
            if no_picture::known(&app.store, f2, &m) {
                return Err(error(404, "no picture"));
            }
            return Ok(Got::Pdf(path, version));
        }
        if !store::is_editable(&path) && !store::is_board(&path) {
            return Err(error(404, "no picture for this kind of file"));
        }
        // A document's picture comes from StarDocs (put_thumb); none for this version yet.
        if store::is_doc(&path) {
            // The last picture is kept until the new one arrives (card 266).
            if let Some((png, old)) = thumbs::stale_look(&app.store, f2, dark) {
                return Ok(Got::Have(png, old));
            }
            return Err(error(404, "no picture of this version yet"));
        }
        if std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0) > thumbs::MAX_READ {
            return Err(error(404, "too big for a picture"));
        }
        Ok(Got::Draw(path, full, version))
    }
    let etag_of = |version: &str| format!("\"{}/{version}\"", thumbs::DRAW_TAG);
    // "You have it", when the browser asked with the tag of this one.
    let has = |version: &str| {
        let etag = etag_of(version);
        (headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()))
            .then(|| Response::builder().status(304).header(header::ETAG, etag).body(Body::empty()).unwrap())
    };
    let (png, version) = match got {
        Err(resp) => return resp,
        Ok(Got::Have(png, v)) => (png, v),
        Ok(Got::Video(path, v)) => {
            let app = app.clone();
            let wanted = v.clone();
            match crate::lockstat::spawn_blocking(move || thumbs::video_poster(&app.store, &file, &path, &wanted)).await {
                Ok(Ok(png)) => (png, v),
                _ => return error(404, "no poster"),
            }
        }
        Ok(Got::Turn { path, light, version: v }) => {
            /// One at a time, as the other drawings. A folder of old documents asks for all of them at
            /// once: they wait here, without a thread each.
            static ONE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
            let made = format!("{v}/{}", old_previews::TAG);
            // Made from this very version before: not made again to say so.
            if let Some(same) = has(&made) {
                return same;
            }
            let turn = ONE.acquire().await;
            let (app, v2) = (app.clone(), v.clone());
            let done = crate::lockstat::spawn_blocking(move || {
                let _turn = turn;
                #[cfg(test)]
                let _busy = old_previews::watch::Busy::new();
                // A broken file must never cost more than its dark preview.
                let make = std::panic::AssertUnwindSafe(|| old_previews::made(&app.store, &path, &v2, &light));
                (std::panic::catch_unwind(make).ok().flatten(), light)
            })
            .await;
            match done {
                Ok((Some(dark), _)) => (dark, made),
                Ok((None, light)) if !exact => (light, v),
                Ok(_) => return error(404, "no picture of this version"),
                Err(_) => return error(500, "server error"),
            }
        }
        Ok(got) => {
            let (store_root, f3) = (app.clone(), file.clone());
            // A 503 would tell the page that the server is away.
            let turn = match &got {
                Got::Pdf(path, _) => match thumbs::pdf_turn().await {
                    Ok(turn) => Some((turn, app.store.full(path))),
                    Err(_) => return error(404, "no picture"),
                },
                _ => None,
            };
            let read = |full: &Path| std::fs::read(full).map_err(|_| "no such file".to_string());
            let (job, v): (DrawJob, String) = match got {
                Got::Draw(path, full, v) => {
                    let id = file.clone();
                    let draw = move |a: &App| {
                        let region = crate::text_region::of_file(&a.store, &id, &path).map_err(|e| e.to_string())?;
                        thumbs::from_bytes(&store::base_of(&path), &read(&full)?, &region)
                    };
                    (Box::new(draw), v)
                }
                Got::Photo(path, v) => (Box::new(move |a| thumbs::tile(&photos::drive_thumb(&a.store, &path)?)), v),
                Got::Pdf(path, v) => {
                    let id = file.clone();
                    (Box::new(move |a: &App| thumbs::from_pdf(&a.store, &id, &path)), v)
                }
                Got::Have(..) | Got::Video(..) | Got::Turn { .. } => unreachable!(),
            };
            let v2 = v.clone();
            let drawn = crate::lockstat::spawn_blocking(move || {
                // Card 312 S3: one drawing per file version; the others that asked meanwhile
                // wait for it and send the picture it kept.
                one_drawing(&store_root.store.root, &f3, &v2, || {
                    if let Some(png) = thumbs::cached(&store_root.store, &f3, &v2) {
                        return Ok(png);
                    }
                    // Found out while this one waited for its turn.
                    if let Some((_turn, full)) = &turn
                        && std::fs::metadata(full).is_ok_and(|m| no_picture::known(&store_root.store, &f3, &m))
                    {
                        return Err("no picture".into());
                    }
                    #[cfg(test)]
                    {
                        *TILE_DRAWS.lock().unwrap_or_else(|e| e.into_inner()).entry(f3.clone()).or_insert(0) += 1;
                    }
                    let png = job(&store_root)?;
                    let _ = thumbs::keep(&store_root.store, &f3, &v2, &png);
                    Ok::<_, String>(png)
                })
            })
            .await;
            match drawn {
                Ok(Ok(png)) => (png, v),
                _ => return error(404, "no picture"),
            }
        }
    };
    if let Some(same) = has(&version) {
        return same;
    }
    let etag = etag_of(&version);
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "private, no-cache")
        .header(header::ETAG, etag)
        .body(Body::from(png))
        .unwrap()
}

/// GET /api/files/ID/picture: a picture's 1024-pixel version (JPEG, or PNG when it has
/// transparency), what the Drive's viewer shows of pictures the browser can't read (TIFF).
/// `?size=256` gives the small one, still the whole picture (never cropped like /thumb's card tile:
/// Photos' My Files tiles). 404: not a picture thumbnails are made of.
pub(crate) async fn picture(app: &Shared, me: Option<auth::User>, file: String, size: u32) -> Response<Body> {
    let got = blocking(app, move |app| -> Result<String, Response<Body>> {
        if sharing::file_role(&app.store, app.auth, me.as_ref(), &file) < sharing::Role::View {
            return Err(error(403, "You don't have access to that."));
        }
        let path = sharing::Access::path_for(&app.store, app.auth, me.as_ref(), &file).ok_or_else(|| error(404, "no such file"))?;
        if !photos::media_of(&path).is_some_and(|(_, thumbs)| thumbs) {
            return Err(error(404, "no picture for this kind of file"));
        }
        Ok(path)
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")));
    let path = match got {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let a = app.clone();
    let made = crate::lockstat::spawn_blocking(move || photos::drive_picture(&a.store, &path, size)).await;
    let Ok(Ok(bytes)) = made else {
        return error(404, "no picture");
    };
    let kind = if bytes.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, kind)
        .header(header::CACHE_CONTROL, "private, no-cache")
        .body(Body::from(bytes))
        .unwrap()
}

/// PUT /api/files/ID/thumb?version=V: StarDocs' picture of the top of page 1 of document ID,
/// taken right after saving version V (thumbs::take says what's refused). `&dark=1`: the same
/// picture drawn for dark mode, kept beside the light one.
pub(crate) async fn put_thumb(app: &Shared, me: Option<auth::User>, file: String, q: &HashMap<String, String>, body: Bytes) -> Response<Body> {
    let version = q.get("version").cloned().unwrap_or_default();
    let dark = q.get("dark").is_some_and(|v| v == "1");
    let r = blocking(app, move |a| {
        let role = sharing::file_role(&a.store, a.auth, me.as_ref(), &file);
        let path = sharing::Access::path_for(&a.store, a.auth, me.as_ref(), &file);
        match path {
            // Card 356 S2: no access answers like a made-up file.
            None => Err(Bad::new(404, "no such file")),
            Some(path) => thumbs::take(&a.store, role, &file, &path, &version, &body, dark),
        }
    })
    .await;
    match r {
        Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
        Some(Err(b)) => error(b.code, &b.msg),
        None => error(500, "server error"),
    }
}

#[cfg(test)]
#[path = "old_previews_tests.rs"]
mod old_previews_tests;

//! Settings > Photos "Delete all face data…" and "Delete all AI tags…" (card 147).
//!
//! - `POST /api/photos/faces/delete` `{"everyone": bool}`: every face found, the names given to
//!   people, merges and "not this person" answers go; the photos themselves are never touched.
//! - `POST /api/photos/tags/delete` `{"everyone": bool}`: every tag a model suggested and the
//!   pictures' fingerprints go; labels people typed themselves are kept elsewhere and stay.
//!
//! Scope: without `everyone` it is the caller's own library: the pictures under their own folder
//! (`<user>/…`) that no other account's folder also holds (faces and tags are kept by picture
//! content, so a picture two accounts hold keeps its data for the other one; the dialog says so).
//! A copy in a shared drive keeps its tags but no faces: none are learned from a drive (card 590). Those pictures are
//! then marked as looked at, so the workers don't rebuild them straight away (face recognition
//! and AI tags are one switch for the whole server). `everyone` is the server's owner only: it
//! empties the lot and turns the feature off, so turning it on again starts over.
//! Reply: `{"deleted": n}` (faces or tags removed).

use std::collections::HashSet;

use axum::body::Body;
use axum::http::Response;
use rusqlite::params;
use serde_json::{Value, json};

use super::index::Index;
use super::{Photos, choices, faces, service, tags};
use crate::{App, auth, error};

type Answer = Result<Value, Response<Body>>;

/// What a delete covers: everything, or these picture keys.
pub enum Scope {
    Everyone,
    Mine(HashSet<String>),
}

fn scope(a: &App, s: &Photos, me: &Option<auth::User>, owner: bool, b: &Value, drives_keep: bool) -> Result<Scope, Response<Body>> {
    if b["everyone"].as_bool() == Some(true) {
        return if owner { Ok(Scope::Everyone) } else { Err(error(403, "Only the server's owner can delete this for everyone.")) };
    }
    match me {
        Some(u) => Ok(Scope::Mine(
            s.with_db(|ix| own_thumbs(ix, &u.username, drives_keep || !a.store.spaces)).map_err(|_| error(500, "couldn't read the index"))?,
        )),
        // No accounts on this server: the one library is everyone's.
        None if !a.auth => Ok(Scope::Everyone),
        None => Err(error(401, "Sign in first.")),
    }
}

/// The picture keys under `user/` that no other folder also holds; without `drives_keep` a copy in
/// a shared drive doesn't count (only on a server with spaces: elsewhere `+...` is any folder).
pub fn own_thumbs(ix: &Index, user: &str, drives_keep: bool) -> rusqlite::Result<HashSet<String>> {
    let prefix = format!("{user}/");
    let but = if drives_keep { String::new() } else { format!("AND NOT {}", super::index::IN_A_DRIVE) };
    let mut st = ix.conn().prepare(&format!(
        "SELECT DISTINCT COALESCE(thumb, hash) AS k FROM photos
         WHERE COALESCE(thumb, hash) IS NOT NULL AND substr(path, 1, length(?1)) = ?1
           AND COALESCE(thumb, hash) NOT IN (
             SELECT COALESCE(p.thumb, p.hash) FROM photos p
             WHERE COALESCE(p.thumb, p.hash) IS NOT NULL AND substr(p.path, 1, length(?1)) != ?1 {but})"
    ))?;
    st.query_map([prefix], |r| r.get(0))?.collect()
}

fn keys(ix: &Index, thumbs: &HashSet<String>) -> rusqlite::Result<()> {
    let c = ix.conn();
    c.execute_batch("CREATE TEMP TABLE IF NOT EXISTS forget_keys(thumb TEXT PRIMARY KEY); DELETE FROM forget_keys;")?;
    let mut ins = c.prepare_cached("INSERT OR IGNORE INTO forget_keys(thumb) VALUES(?1)")?;
    for t in thumbs {
        ins.execute([t])?;
    }
    Ok(())
}

/// Deletes face data in `scope` (`user` loses all their names). Returns (faces deleted, the
/// picture keys whose face crops should go; `None` = all of them).
pub fn delete_faces(ix: &Index, scope: &Scope, user: &str, model: &str) -> rusqlite::Result<(usize, Option<Vec<String>>)> {
    take_faces(ix, scope, user, model, false)
}

/// The same for a deletion done before, which a copy of the list doesn't know (choices.rs).
pub(super) fn delete_faces_again(ix: &Index, scope: &Scope, user: &str, model: &str) -> rusqlite::Result<(usize, Option<Vec<String>>)> {
    take_faces(ix, scope, user, model, true)
}

fn take_faces(ix: &Index, scope: &Scope, user: &str, model: &str, again: bool) -> rusqlite::Result<(usize, Option<Vec<String>>)> {
    let c = ix.conn();
    faces::atomic(ix, "forget_faces", || match scope {
        Scope::Everyone => {
            if again {
                super::decisions_ix::let_go(c, None)?;
            } else {
                super::decisions_ix::note_reset(c, user)?; // s3-forget
            }
            faces::confirmed_table(c)?;
            let n = c.execute("DELETE FROM faces", [])?;
            c.execute_batch(
                "DELETE FROM face_confirmed; DELETE FROM face_not; DELETE FROM faces_done; DELETE FROM person_names; DELETE FROM people;",
            )?;
            super::same_faces::forget_all(c)?;
            faces::set_setting(ix, "faces", "off")?;
            Ok((n, None))
        }
        Scope::Mine(thumbs) => {
            keys(ix, thumbs)?;
            let gone: Vec<String> = c
                .prepare("SELECT DISTINCT thumb FROM faces WHERE thumb IN (SELECT thumb FROM forget_keys)")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let ids: Vec<i64> = c
                .prepare("SELECT id FROM faces WHERE thumb IN (SELECT thumb FROM forget_keys)")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let waiting: Vec<String> = c
                .prepare("SELECT k FROM decision_wait WHERE thumb IN (SELECT thumb FROM forget_keys)")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if again {
                super::decisions_ix::let_go(c, Some((user, &waiting)))?;
            } else {
                super::decisions_ix::note_forget(c, user, &ids, &waiting, user)?; // s3-forget
            }
            c.execute("DELETE FROM face_not WHERE face IN (SELECT id FROM faces WHERE thumb IN (SELECT thumb FROM forget_keys))", [])?;
            let n = c.execute("DELETE FROM faces WHERE thumb IN (SELECT thumb FROM forget_keys)", [])?;
            faces::confirmed_table(c)?;
            c.execute("DELETE FROM face_confirmed WHERE face NOT IN (SELECT id FROM faces)", [])?;
            // Looked at already: the worker leaves these pictures alone.
            c.execute(
                "INSERT OR REPLACE INTO faces_done(thumb, model, detect) SELECT thumb, ?1, ?2 FROM forget_keys",
                params![model, faces::DETECT_VERSION],
            )?;
            super::same_faces::forgotten(c)?;
            c.execute("DELETE FROM person_names WHERE user = ?1", [user])?;
            c.execute("DELETE FROM people WHERE id NOT IN (SELECT person FROM faces WHERE person IS NOT NULL)", [])?;
            Ok((n, Some(gone)))
        }
    })
}

/// Deletes the model-made tags and fingerprints in `scope`. Labels people typed are not in these
/// tables, and "taken off" answers (`ai_tags_removed`) stay too. Returns the tags deleted.
pub fn delete_tags(ix: &Index, scope: &Scope, model: &str) -> rusqlite::Result<usize> {
    let c = ix.conn();
    faces::atomic(ix, "forget_tags", || match scope {
        Scope::Everyone => {
            let n = c.execute("DELETE FROM ai_tags", [])?;
            c.execute_batch("DELETE FROM ai_tags_done; DELETE FROM ai_fingerprints;")?;
            tags::set_on(ix, false)?;
            super::lookalike_ai::ai_forget(ix)?;
            Ok(n)
        }
        Scope::Mine(thumbs) => {
            keys(ix, thumbs)?;
            let n = c.execute("DELETE FROM ai_tags WHERE thumb IN (SELECT thumb FROM forget_keys)", [])?;
            c.execute("DELETE FROM ai_fingerprints WHERE thumb IN (SELECT thumb FROM forget_keys)", [])?;
            c.execute("DELETE FROM ai_tags_done WHERE thumb IN (SELECT thumb FROM forget_keys)", [])?;
            c.execute("INSERT INTO ai_tags_done(thumb, model, version) SELECT thumb, ?1, ?2 FROM forget_keys", params![model, tags::TAGS_VERSION])?;
            super::lookalike_ai::ai_forget(ix)?;
            Ok(n)
        }
    })
}

/// Whether `name` starts with `<key>-` for some key in `keys` (one set lookup per dash in the
/// name; it was a scan of every key per file, card 341).
pub(super) fn names_key(name: &str, keys: &HashSet<&str>) -> bool {
    name.match_indices('-').any(|(i, _)| keys.contains(&name[..i]))
}

/// Removes cached face crops (`thumbs/xx/<key>-…-face<id>-….jpg`) for `thumbs`, or all of them.
fn drop_crops(s: &Photos, thumbs: Option<&[String]>) {
    drop_crops_in(&s.cache.join("thumbs"), thumbs);
}

/// Deletes the face crops under `base` (all of them, or those of `thumbs`).
pub(super) fn drop_crops_in(base: &std::path::Path, thumbs: Option<&[String]>) {
    let dirs: Vec<std::path::PathBuf> = match thumbs {
        Some(t) => {
            t.iter().filter(|k| k.len() > 2 && k.is_char_boundary(2)).map(|k| base.join(&k[..2])).collect::<HashSet<_>>().into_iter().collect()
        }
        None => std::fs::read_dir(base).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default(),
    };
    let keys: Option<HashSet<&str>> = thumbs.map(|t| t.iter().map(String::as_str).collect());
    for dir in dirs {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ours = keys.as_ref().is_none_or(|k| names_key(&name, k));
            if ours && name.contains("-face") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

pub fn faces_route(a: &App, me: &Option<auth::User>, owner: bool, b: &Value) -> Answer {
    let s = service(&a.store).ok_or_else(|| error(503, "Photos aren't available on this server."))?;
    let scope = scope(a, &s, me, owner, b, false)?;
    let user = me.as_ref().map_or("", |u| u.username.as_str());
    let model = s.face_model().to_string();
    let whose = matches!(scope, Scope::Mine(_)).then_some(user);
    let (n, crops) =
        s.with_db(|ix| choices::change(ix, &s.meta, Some(whose), || delete_faces(ix, &scope, user, &model))).map_err(|e| error(500, &e))?;
    drop_crops(&s, crops.as_deref());
    super::index_start::drop_aside(&s.cache.join("index.sqlite"), &s.meta);
    s.ml.poke();
    Ok(json!({"deleted": n}))
}

pub fn tags_route(a: &App, me: &Option<auth::User>, owner: bool, b: &Value) -> Answer {
    let s = service(&a.store).ok_or_else(|| error(503, "Photos aren't available on this server."))?;
    let scope = scope(a, &s, me, owner, b, true)?;
    let model = s.tags_model();
    let n = match scope {
        // It switches AI tags off too.
        Scope::Everyone => s.with_db(|ix| choices::change(ix, &s.meta, None, || delete_tags(ix, &scope, model))).map_err(|e| error(500, &e)),
        Scope::Mine(_) => s.with_db(|ix| delete_tags(ix, &scope, model)).map_err(|_| error(500, "couldn't delete the AI tags")),
    }?;
    s.ml.poke();
    Ok(json!({"deleted": n}))
}

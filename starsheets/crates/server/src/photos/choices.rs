//! Card 702: what was deleted or switched since a copy of the list was made. The list of pictures
//! may come back from a copy (index_start.rs); what people took away before must not come with it.
//!
//! [`FILE`] in the settings folder holds an id for each "Delete all face data…" (one account's own
//! or everyone's) and how the switches of People and AI tags stand. It is on the disk before the
//! deletion or the switch counts ([`change`]): can't it be written, nothing happens. The list
//! holds the ids it has had ([`KNOWN`]), and every start does the missing ones again before
//! anything reads the list ([`catch_up`]). No clock is asked: an id is done once per list and
//! never again, so faces found later are safe from it.
//!
//! Without a readable file no copy is taken ([`may_take`]). A healthy list goes on without it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::index::{Index, SCHEMA, file_version};
use super::{decisions, faces, forget, index_start};

pub(super) const FILE: &str = "photos-choices.json";
const VERSION: u64 = 1;
/// The list's setting with the file's `rev` it last took in, and every id it has had.
const KNOWN: &str = "choices";
const SWITCHES: [&str; 4] = ["faces", "ai_tags", "ai_describe", "ai_tags_model"];

/// "All face data deleted": by `user` in their own library, or for everyone.
#[derive(Clone, Serialize, Deserialize)]
struct Deleted {
    id: String,
    user: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Choices {
    version: u64,
    /// Another one each time the file is written.
    rev: String,
    deleted: Vec<Deleted>,
    switches: BTreeMap<String, String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Known {
    rev: String,
    /// All of them, also those the file no longer needs: an older file may come back.
    applied: Vec<Deleted>,
}

enum Kept {
    Missing,
    Here(Choices),
    Damaged(String),
    /// From a newer version, or not readable now: never written over.
    Closed(String),
}

fn read(meta: &Path) -> Kept {
    let bytes = match fs::read(meta.join(FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Kept::Missing,
        Err(e) => return Kept::Closed(e.to_string()),
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) if v["version"].as_u64().is_some_and(|n| n > VERSION) => Kept::Closed("made by a newer Starbase".into()),
        Ok(v) => serde_json::from_value(v).map_or_else(|e| Kept::Damaged(e.to_string()), Kept::Here),
        Err(e) => Kept::Damaged(e.to_string()),
    }
}

fn put(meta: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = meta.join(format!("{FILE}.tmp"));
    crate::store::write_synced(&tmp, bytes)?;
    fs::rename(&tmp, meta.join(FILE)).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    crate::store::sync_dir(meta);
    Ok(())
}

fn known(c: &Connection) -> rusqlite::Result<Option<Known>> {
    Ok(index_start::setting(c, KNOWN)?.and_then(|t| serde_json::from_str(&t).ok()))
}

fn switches(ix: &Index) -> BTreeMap<String, String> {
    SWITCHES.iter().filter_map(|k| Some((k.to_string(), faces::setting(ix, k)?))).collect()
}

/// Everyone's deletion covers those before it, a person's own their last one.
fn add(all: &mut Vec<Deleted>, d: Deleted) {
    all.retain(|o| d.user.is_some() && o.user != d.user);
    all.push(d);
}

/// Writes the file as `file` with the switches of the list, and notes in the list that it has that.
fn save(ix: &Index, meta: &Path, mut file: Choices, mut k: Known) -> rusqlite::Result<()> {
    (file.version, file.rev, file.switches) = (VERSION, crate::store::random_hex(8), switches(ix));
    k.rev = file.rev.clone();
    faces::set_setting(ix, KNOWN, &json(&k)?)?;
    put(meta, json(&file)?.as_bytes()).map_err(said)
}

fn json(v: &impl Serialize) -> rusqlite::Result<String> {
    serde_json::to_string(v).map_err(said)
}

fn said(e: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

fn from_list(k: &Known) -> Choices {
    let mut c = Choices::default();
    k.applied.iter().for_each(|d| add(&mut c.deleted, d.clone()));
    c
}

/// Does `act` (a deletion of face data by `deleted`, None inside: for everyone; or a switch) so that
/// no copy brings it back: the file first, then the list. An error is for the person: neither has it.
pub(super) fn change<T>(ix: &Index, meta: &Path, deleted: Option<Option<&str>>, act: impl FnOnce() -> rusqlite::Result<T>) -> Result<T, String> {
    let failed = |e: String| {
        eprintln!("Photos: a choice couldn't be saved ({}: {e}). Nothing was changed.", meta.join(FILE).display());
        "This couldn't be saved. Nothing was changed. Is the server's disk full?".to_string()
    };
    let was = fs::read(meta.join(FILE)).ok();
    let kept = read(meta);
    if let Kept::Closed(e) = kept {
        return Err(failed(e));
    }
    let done = faces::atomic(ix, "choice", || {
        let out = act()?;
        let mut k = known(ix.conn())?.unwrap_or_default();
        let mut file = if let Kept::Here(c) = kept { c } else { from_list(&k) };
        if let Some(user) = deleted {
            let d = Deleted { id: decisions::new_id(), user: user.map(String::from) };
            add(&mut file.deleted, d.clone());
            k.applied.push(d);
        }
        save(ix, meta, file, k).map(|()| out)
    });
    done.map_err(|e| {
        if !ix.conn().is_autocommit() {
            let _ = ix.conn().execute_batch("ROLLBACK");
        }
        // The list may have failed after the file was written.
        let _ = match &was {
            Some(b) if fs::read(meta.join(FILE)).ok().as_ref() != Some(b) => put(meta, b),
            None => fs::remove_file(meta.join(FILE)),
            _ => Ok(()),
        };
        failed(e.to_string())
    })
}

/// Whether a list may come from one of `copies`: only when it can be told what was deleted since.
/// Where no list ever had the file, copies need none. The message names every file that is in the
/// way of starting with an empty list.
pub(super) fn may_take(index: &Path, meta: &Path, copies: &[PathBuf]) -> Result<(), String> {
    let mut lists = index_start::places(index, meta);
    lists.insert(0, index.to_path_buf());
    // One from a newer version isn't opened, and counts as marked.
    let newer = |p: &PathBuf| file_version(p).is_some_and(|v| v > SCHEMA);
    let marked = |p: &PathBuf| newer(p) || index_start::open(p).and_then(|c| known(&c)).is_ok_and(|k| k.is_some());
    let why = match read(meta) {
        Kept::Here(_) => return Ok(()),
        _ if !copies.iter().any(|p| p.is_file()) => return Ok(()),
        Kept::Missing if !lists.iter().any(marked) => return Ok(()),
        Kept::Missing => "it is missing".to_string(),
        Kept::Damaged(e) | Kept::Closed(e) => e,
    };
    lists.insert(0, meta.join(FILE));
    let all: Vec<String> = lists.iter().filter(|p| p.symlink_metadata().is_ok()).map(|p| p.display().to_string()).collect();
    Err(format!(
        "Photos doesn't start: its list of pictures must come from a copy, and the file that says what was deleted since that copy can't be used: {} ({why}). Nothing was changed. Let the server read this file, or bring it back from a backup, and start Starbase again. To start with an empty list instead, move all of these files to another folder first: {}. Move all of them, also the list itself: a list that is left behind is used as it is. The folders Photos is on for and its settings are then chosen again.",
        meta.join(FILE).display(),
        all.join(", ")
    ))
}

/// At every start, before anything reads the list: what the file says was deleted and the list
/// hasn't had is done again, and the switches stand as in the file. `cache`: the folder of the list.
pub(super) fn catch_up(ix: &Index, cache: &Path, meta: &Path, spaces: bool, model: &str) -> Result<(), String> {
    let words = |e: rusqlite::Error| format!("Photos doesn't start: it can't bring its list of pictures up to date ({e}). Start Starbase again.");
    let k = known(ix.conn()).map_err(words)?;
    let file = match (read(meta), &k) {
        // A switch changed by an older version is only in the list.
        (Kept::Here(c), Some(k)) if c.rev == k.rev && c.switches == switches(ix) => return Ok(()),
        (Kept::Here(c), k) if k.as_ref().is_none_or(|k| c.rev != k.rev) => c,
        (Kept::Closed(e), _) => {
            eprintln!("Photos: can't use {} ({e}); the list of pictures in place is used as it is.", meta.join(FILE).display());
            return Ok(());
        }
        (kept, k) => {
            // Only a copy: a list that was in use all the time lost nothing, and what it holds may
            // have been found since the deletion.
            if k.is_none() && matches!(kept, Kept::Missing) && ix.just_copied().map_err(words)? {
                index_start::forget_since(ix, meta)?;
            }
            let k = known(ix.conn()).map_err(words)?.unwrap_or_default();
            // A new server has no settings folder yet: the next start writes it.
            if meta.is_dir()
                && let Err(e) = faces::atomic(ix, "choices", || save(ix, meta, from_list(&k), k))
            {
                eprintln!("Photos: can't write {} ({e}); tried again at the next start.", meta.join(FILE).display());
            }
            return Ok(());
        }
    };
    let mut k = k.unwrap_or_default();
    let mut crops = Vec::new();
    faces::atomic(ix, "choices", || {
        for d in &file.deleted {
            if k.applied.iter().any(|a| a.id == d.id) {
                continue;
            }
            let scope = match &d.user {
                Some(u) => forget::Scope::Mine(forget::own_thumbs(ix, u, !spaces)?),
                None => forget::Scope::Everyone,
            };
            crops.push(forget::delete_faces_again(ix, &scope, d.user.as_deref().unwrap_or_default(), model)?.1);
            k.applied.push(d.clone());
        }
        for (s, v) in file.switches.iter().filter(|(s, _)| SWITCHES.contains(&s.as_str())) {
            faces::set_setting(ix, s, v)?;
        }
        k.rev = file.rev.clone();
        faces::set_setting(ix, KNOWN, &json(&k)?)
    })
    .map_err(words)?;
    for c in &crops {
        forget::drop_crops_in(&cache.join("thumbs"), c.as_deref());
    }
    if !crops.is_empty() {
        index_start::drop_aside(&cache.join("index.sqlite"), meta);
    }
    Ok(())
}

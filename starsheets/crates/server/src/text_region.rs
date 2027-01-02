//! Card 668: a text file (.csv, .tsv) says nothing about the region of its dates. It is read with its owner's (their
//! Sheets formats), never with that of whoever happens to open it first: 03/04/2026 is one day for everybody.
//!
//! Card 691: and it stays that day. Before anything that would change it (the owner picks another region, the file gets
//! another owner, it is copied), the region it is read with now is noted under the file's id in `regions.json`; if that
//! can't be written, the change isn't made. A file without a note is read with its owner's region, whatever that is.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gridcraft_engine::Session;
use serde_json::{Map, Value, json};
use starbase_templates::kinds::holds_one_sheet;
use starsheets_sync::InputLocale;
use starsheets_sync::region::file_region;

use crate::store::{Store, failed_reads, space_of, transfer};
use crate::{auth, kept_by_name, sharing, spaces};

type Index = BTreeMap<String, String>;

/// What the person is told when a region can't be noted, so that what would change it isn't done.
const NOT_NOTED: &str = "Starbase couldn't note how the dates in your CSV and TSV files are read, so nothing was changed. Try again.";

/// [`NOT_NOTED`] for somebody who picked another region: their browser keeps the choice and sends it again.
pub(crate) const CHOICE_WAITS: &str =
    "Starbase couldn't note how the dates in your CSV and TSV files are read, so your choice isn't saved yet. Starbase tries again by itself.";

/// The region in somebody's settings.
pub(crate) fn chosen(settings: &Map<String, Value>) -> InputLocale {
    file_region(settings.get("sheets.formats").and_then(|f| f.get("v")))
}

/// The region of `owner`'s text files. Nobody (a shared drive, no sign-in), nothing chosen or a setting that can't be
/// read: day first.
pub(crate) fn of(store: &Store, owner: &str) -> InputLocale {
    let who = auth::users(store).into_iter().find(|u| u.username == owner);
    who.and_then(|u| spaces::settings(store, &u).ok()).map_or_else(|| file_region(None), |s| chosen(&s))
}

/// [`of`], to be noted: what can't be read is an error, never day first.
fn sure(store: &Store, owner: &str) -> io::Result<InputLocale> {
    let all = kept_by_name::whole(store, "users.json").map_err(not_noted)?;
    let Some(who) = auth::accounts(&all).iter().map(auth::to_user).find(|u| u.username == owner) else { return Ok(file_region(None)) };
    spaces::settings(store, &who).map(|s| chosen(&s)).map_err(|e| not_noted(io::Error::other(e.message().to_string())))
}

/// The region of the file `id` at `path`. An error: it has a note that can't be read, and nobody guesses.
pub(crate) fn of_file(store: &Store, id: &str, path: &str) -> io::Result<InputLocale> {
    // Any other kind of file says itself what its dates are.
    if !holds_one_sheet(path) {
        return Ok(file_region(None));
    }
    // The owner's first: a choice made in between has noted the old one by then.
    let owners = of(store, &sharing::owner_of(store, path));
    let noted = noted(&*notes(store)?, id)?;
    Ok(noted.unwrap_or(owners))
}

// ---------------------------------------------------------------- the notes

fn list(store: &Store) -> PathBuf {
    store.meta().join("regions.json")
}

fn notes(store: &Store) -> io::Result<Arc<Map<String, Value>>> {
    let notes = store.try_load_json_kept(&list(store))?;
    // A damaged or empty list reads as one without notes.
    if notes.is_empty() { kept_by_name::whole(store, "regions.json").map(Arc::new) } else { Ok(notes) }
}

fn noted(notes: &Map<String, Value>, id: &str) -> io::Result<Option<InputLocale>> {
    let read =
        |v: &Value| Some(InputLocale { day_first: v["day_first"].as_bool()?, date: v["date"].as_str()?.to_string(), ..InputLocale::default() });
    notes.get(id).map(|v| read(v).ok_or_else(|| io::Error::other("how this file's dates are read is damaged"))).transpose()
}

fn not_noted(e: io::Error) -> io::Error {
    if failed_reads::is_not_saved(&e) && e.to_string() == NOT_NOTED { e } else { failed_reads::but(&e, NOT_NOTED) }
}

/// Notes the files that have no note yet, all in one write. The caller holds the store lock.
fn note(store: &Store, new: Vec<(String, InputLocale)>) -> io::Result<()> {
    if new.is_empty() {
        return Ok(());
    }
    let before = notes(store).map_err(not_noted)?;
    let mut all = (*before).clone();
    for (id, region) in new {
        all.entry(id).or_insert_with(|| json!({"day_first": region.day_first, "date": region.date}));
    }
    if all.len() == before.len() { Ok(()) } else { store.save_json_unrelated(&list(store), &Value::Object(all)).map_err(not_noted) }
}

/// These files are gone for good (an id never comes back). A note that stays by mistake does nothing.
pub(crate) fn forget<'a>(store: &Store, ids: impl IntoIterator<Item = &'a str>) {
    let Ok(before) = notes(store) else { return };
    let gone: Vec<&str> = ids.into_iter().filter(|id| before.contains_key(*id)).collect();
    if gone.is_empty() {
        return;
    }
    let mut all = (*before).clone();
    gone.iter().for_each(|id| drop(all.remove(*id)));
    if let Err(e) = store.save_json_unrelated(&list(store), &Value::Object(all)) {
        eprintln!("the regions of {} deleted files stay noted: {e}", gone.len());
    }
}

// ---------------------------------------------------------------- before a change

/// Notes `region` for every text file in `index` and in the Bin whose path is one of `theirs`, and that has no note.
/// It is only asked for when there is one.
fn keep(store: &Store, index: &Index, region: impl FnOnce() -> io::Result<InputLocale>, theirs: impl Fn(&str) -> bool) -> io::Result<()> {
    let bins = kept_by_name::whole(store, "bin.json").map_err(not_noted)?;
    let binned: Index = bins.values().flat_map(places).collect();
    let mut texts = index.iter().chain(&binned).filter(|(_, path)| holds_one_sheet(path) && theirs(path)).map(|(id, _)| id).peekable();
    if texts.peek().is_none() {
        return Ok(());
    }
    let notes = notes(store).map_err(not_noted)?;
    let new: Vec<&String> = texts.filter(|id| !notes.contains_key(*id)).collect();
    if new.is_empty() {
        return Ok(());
    }
    let region = region()?;
    note(store, new.into_iter().map(|id| (id.clone(), region.clone())).collect())
}

/// [`keep`] for what is `owner`'s, as it is read now: they get another region, or their files another owner.
pub(crate) fn keep_all_of(store: &Store, index: &Index, owner: &str) -> io::Result<()> {
    keep(store, index, || sure(store, owner), |path| space_of(path) == owner)
}

/// [`keep`] when the accounts are turned on: what was `owner`'s goes to whoever put it there.
pub(crate) fn keep_before_sign_in(store: &Store, index: &Index, owner: &str, was: impl Fn(&str) -> bool) -> io::Result<()> {
    keep(store, index, || sure(store, owner), was)
}

/// [`keep`] before `person` changes the region they have now. Without sign-in every file is the server's owner's.
pub(crate) fn keep_for(store: &Store, person: &str, now: &InputLocale) -> io::Result<()> {
    if !store.spaces && sharing::server_owner(store) != person {
        return Ok(());
    }
    keep(store, &store.load_index(), || Ok(now.clone()), |path| !store.spaces || space_of(path) == person)
}

/// [`keep`] for what is in `top`, before it goes to another owner.
pub(crate) fn keep_inside(store: &Store, index: &Index, top: &str) -> io::Result<()> {
    keep(
        store,
        index,
        || sure(store, &sharing::owner_of(store, top)),
        |path| path.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
    )
}

/// Where the files of a Bin record were, by id.
pub(crate) fn places(binned: &Value) -> Index {
    let top = binned["original"].as_str().unwrap_or("");
    let files = binned["files"].as_object().into_iter().flatten();
    files.filter_map(|(sub, id)| Some((id.as_str()?.to_string(), under(top, sub)))).collect()
}

pub(crate) fn under(top: &str, sub: &str) -> String {
    if sub.is_empty() { top.to_string() } else { format!("{top}/{sub}") }
}

/// The ids are about to go from the places in `old` to those in `new`: a text file that gets another owner keeps the
/// region of the one before.
pub(crate) fn before_move(store: &Store, old: &Index, new: &Index) -> io::Result<()> {
    if !store.spaces {
        return Ok(());
    }
    // Both in order of id: one pass, as this is asked at every save of the ids.
    let mut was = old.iter().peekable();
    let crossing: Vec<(&String, &str)> = new
        .iter()
        .filter_map(|(id, to)| {
            while was.next_if(|(other, _)| *other < id).is_some() {}
            let (_, from) = was.next_if(|(other, _)| *other == id)?;
            (from != to && space_of(from) != space_of(to) && holds_one_sheet(to)).then(|| (id, space_of(from)))
        })
        .collect();
    if crossing.is_empty() {
        return Ok(());
    }
    let notes = notes(store).map_err(not_noted)?;
    let mut owners = BTreeMap::new();
    let mut new = Vec::new();
    for (id, owner) in crossing.into_iter().filter(|(id, _)| !notes.contains_key(*id)) {
        if !owners.contains_key(owner) {
            owners.insert(owner, sure(store, owner)?);
        }
        new.push((id.clone(), owners[owner].clone()));
    }
    note(store, new)
}

/// The text files in a copy at `top`, by their place in it; a single file is "" and called `name`.
pub(crate) fn texts_in(top: &Path, name: &str) -> io::Result<Vec<String>> {
    let hidden = |rel: &str| rel.split('/').any(|part| part.starts_with('.'));
    let text = |rel: &str| holds_one_sheet(if rel.is_empty() { name } else { rel });
    Ok(transfer::listing(top, None)?.into_iter().filter(|(rel, what)| !what.0 && !hidden(rel) && text(rel)).map(|(rel, _)| rel).collect())
}

/// `texts` (new id, place in the copy) are a copy of what is at `src`: each is read as its source is now.
pub(crate) fn of_copy(store: &Store, index: &Index, src: &str, texts: &[(String, String)]) -> io::Result<()> {
    if texts.is_empty() {
        return Ok(());
    }
    let notes = notes(store).map_err(not_noted)?;
    let ids: HashMap<&str, &str> = index.iter().map(|(id, path)| (path.as_str(), id.as_str())).collect();
    let mut owners = None;
    let mut new = Vec::new();
    for (id, rel) in texts {
        let source = ids.get(under(src, rel).as_str()).map(|of| noted(&notes, of)).transpose().map_err(not_noted)?.flatten();
        if source.is_none() && owners.is_none() {
            owners = Some(sure(store, &sharing::owner_of(store, src))?);
        }
        let region = source.or_else(|| owners.clone()).unwrap_or_default();
        new.push((id.clone(), region));
    }
    note(store, new)
}

/// Opens the file `name` with `bytes` in a session of its own, read with `region` when it is a text file.
pub(crate) fn open(name: &str, bytes: &[u8], region: &InputLocale) -> Result<Session, String> {
    if let Some(why) = starbase_templates::kinds::not_text(name, bytes) {
        return Err(why.into());
    }
    let bytes = starbase_templates::kinds::whole_letters(name, bytes);
    let mut s = Session::new();
    let _turn = holds_one_sheet(name).then(|| region.enter());
    s.execute("file.open", json!({ "name": name, "base64": gridcraft_engine::io::base64_encode(bytes) })).map_err(|e| e.to_string())?;
    Ok(s)
}

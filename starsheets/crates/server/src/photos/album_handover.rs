//! Card 694: the albums of an account that is gone go to the owner who gets its files. They can
//! stop at any point and be handed over again: nothing of theirs is deleted before it is saved with
//! the new owner, and an album somebody has already is not given twice.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::albums::{self, files_of};
use super::shared_albums::{drop_adder, drop_member, edited, is_shared, save_lists, shows};
use crate::photolink::Handed;
use crate::sharing::Access;
use crate::store::{Store, base_of, failed_reads, join, space_of};
use crate::{auth, spaces};

/// Which pictures of `from`'s albums `to` gets with them. One rule: afterwards nobody sees a picture in
/// an album who couldn't see it there before.
struct Rights<'a> {
    store: &'a Store,
    from: &'a str,
    to: &'a str,
    users: &'a [auth::User],
    paths: HashMap<String, String>,
    /// The files in the Bins, by id: whether it was deleted from `from`'s folder.
    deleted: HashMap<String, bool>,
    /// Where `from`'s folder went, when an earlier try moved it already. Never a folder that only has such a name.
    folder: Option<String>,
    /// It is not with `to`: on a shared drive, or with somebody who is no owner any more.
    elsewhere: bool,
    locked: HashMap<String, String>,
    accs: HashMap<String, Option<Access>>,
}

impl<'a> Rights<'a> {
    fn new(store: &'a Store, users: &'a [auth::User], from: &'a str, to: &'a str) -> io::Result<Rights<'a>> {
        crate::kept_by_name::whole(store, "index.json")?;
        let (_, ids) = store.read_whole("index.json")?;
        let paths = ids.into_iter().filter_map(|(id, p)| Some((id, p.as_str()?.to_string()))).collect();
        let locked = super::locked::all(store)?;
        let folder = if users.iter().any(|u| u.username == from) { None } else { spaces::moved_to(store, from)? };
        let elsewhere = folder.as_deref().is_some_and(|at| space_of(at) != to);
        let mut rights = Rights { store, from, to, users, paths, deleted: HashMap::new(), folder, elsewhere, locked, accs: HashMap::new() };
        for (key, rec) in crate::kept_by_name::whole(store, "bin.json")? {
            let was = rec["original"].as_str().unwrap_or(&key);
            // The folder that went to somebody can be in their Bin itself, or in a folder that is.
            let at = join(rec["bin"].as_str().unwrap_or(".bin"), &base_of(&key));
            for (rest, id) in rec["files"].as_object().into_iter().flatten() {
                let theirs = (rights.theirs_at(was) || rights.theirs_at(&join(&at, rest))) && !crate::mounts::private_path(was);
                rights.deleted.extend(id.as_str().map(|id| (id.to_string(), theirs)));
            }
        }
        Ok(rights)
    }

    /// Whether `path` is in `from`'s folder, where that is now.
    fn theirs_at(&self, path: &str) -> bool {
        [Some(self.from), self.folder.as_deref()].into_iter().flatten().any(|f| path.strip_prefix(f).is_some_and(|rest| rest.starts_with('/')))
    }

    /// Whether `file` is one of `from`'s own. One of a server folder that was attached in their folder is too:
    /// it is detached by now, so it shows to nobody.
    fn own(&self, file: &str) -> bool {
        self.deleted.get(file) == Some(&true) || self.paths.get(file).is_some_and(|p| self.theirs_at(p))
    }

    /// Whether `who` may pass `file` on to everyone in an album.
    fn may_pass_on(&mut self, who: &str, file: &str) -> bool {
        let (store, users, from) = (self.store, self.users, self.from);
        let acc = self.accs.entry(who.to_string()).or_insert_with(|| {
            let gone = || auth::User { username: who.into(), name: String::new(), colour: String::new(), owner: false, id: String::new() };
            // `from` as they were: their shares are still there.
            let user = users.iter().find(|u| u.username == who).cloned().or_else(|| (who == from).then(gone))?;
            Some(Access::new(store, true, Some(&user)))
        });
        // One on a shared drive they aren't in isn't in their view at all.
        acc.as_ref().is_some_and(|acc| acc.file_paths.contains_key(file) && acc.may_pass_on(file))
    }

    /// Whether `file`, put in by `adder` (none: by `from`), stays in one of `from`'s albums: their own that
    /// comes to `to`, or one that somebody passed on to the whole album until now, and somebody still does.
    fn stays(&mut self, adder: Option<&str>, file: &str) -> bool {
        let own = self.own(file);
        if own && !(self.elsewhere && self.paths.get(file).is_none_or(|p| space_of(p) != self.from)) {
            return true;
        }
        // Somebody else's, in a Bin or in a Locked: nobody can tell who will see it when it comes back.
        if self.deleted.contains_key(file) || self.locked.contains_key(file) {
            return false;
        }
        // Not there at all, as on a server folder that is detached: it shows to nobody, and isn't lost unsaid.
        if !self.paths.contains_key(file) {
            return true;
        }
        own && self.may_pass_on(self.to, file)
            || adder.is_some_and(|who| who != self.from && self.may_pass_on(who, file))
            || self.may_pass_on(self.from, file) && self.may_pass_on(self.to, file)
    }

    /// `from`'s albums `all` as `to` gets them.
    fn theirs(&mut self, mut all: Vec<Value>) -> (Vec<Value>, Handed) {
        let mut handed = Handed { albums: all.len(), ..Handed::default() };
        for al in &mut all {
            let out: HashSet<String> = files_of(al).into_iter().filter(|f| !self.stays(al["added"][f].as_str(), f)).collect();
            // Each one is counted, whether it showed or not: nobody is told why.
            handed.left_out += out.len();
            if let Some(files) = al["files"].as_array_mut() {
                files.retain(|f| !f.as_str().is_some_and(|f| out.contains(f)));
            }
            if let Some(added) = al.get_mut("added").and_then(Value::as_object_mut) {
                added.retain(|f, _| !out.contains(f));
            }
            // What was taken out can be put back for a day: by the same rule.
            if let Some(removed) = al.get_mut("removed").and_then(Value::as_object_mut) {
                removed.retain(|f, r| self.stays(r[1].as_str(), f));
            }
            drop_adder(al, self.from);
            drop_member(al, self.to);
            if is_shared(al) {
                // The names on faces are the new owner's now: these people see them when he says so.
                handed.names_off += usize::from(shows(al, "show_names"));
                al["show_names"] = json!(false);
            }
        }
        (all, handed)
    }
}

/// `who`'s albums; an error when they can't be read.
fn list(store: &Store, who: &str) -> io::Result<Vec<Value>> {
    let unread = |e: io::Error| io::Error::new(e.kind(), format!("{who}'s albums can't be read: {}.", e.to_string().trim_end_matches('.')));
    match spaces::try_json_strict(store, &albums::path_for(store, who)).map_err(unread)?.remove("albums") {
        None => Ok(Vec::new()),
        Some(Value::Array(all)) => Ok(all),
        Some(_) => Err(unread(io::Error::new(io::ErrorKind::InvalidData, "the list is damaged"))),
    }
}

/// `look`, and an error if a read failed meanwhile.
fn sure<T>(look: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let failed = failed_reads::count_here();
    let got = look()?;
    if failed_reads::count_here() == failed { Ok(got) } else { Err(io::Error::other("The albums can't be handed over: a list can't be read.")) }
}

/// `from`'s albums, or the name its list gets when it is damaged for good: then it is put aside, and the
/// rest goes on without it. One that can't be read just now is an error.
fn theirs_or_aside(store: &Store, from: &str) -> io::Result<(Vec<Value>, Option<PathBuf>)> {
    let e = match list(store, from) {
        Ok(all) => return Ok((all, None)),
        Err(e) => e,
    };
    let path = albums::path_for(store, from);
    let whole = |b: Vec<u8>| serde_json::from_slice::<Map<String, Value>>(&b).is_ok_and(|m| m.get("albums").is_none_or(Value::is_array));
    if std::fs::read(&path).map_or(true, whole) {
        return Err(e);
    }
    let name = format!("{}.damaged-{}", path.display(), chrono::Utc::now().format("%Y-%m-%d"));
    let names = std::iter::once(name.clone()).chain((2..).map(|n| format!("{name}-{n}"))).map(PathBuf::from);
    Ok((Vec::new(), names.into_iter().find(|p| p.symlink_metadata().is_err())))
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// What [`hand_over`] would do now.
pub(crate) fn preview(store: &Store, from: &str, to: &str) -> io::Result<Handed> {
    let (all, aside) = theirs_or_aside(store, from)?;
    let handed = sure(|| Ok(Rights::new(store, &auth::users(store), from, to)?.theirs(all).1))?;
    Ok(Handed { aside: aside.as_deref().map(file_name), ..handed })
}

/// After `from`'s account is removed, while what was shared with them is still known: their albums
/// go to `to`, and in other people's albums `to` stands for them as the one who put in the pictures
/// from their folder. Nothing in anybody's albums names them any more.
/// `users`: everybody who has an account. Call under the store lock.
pub(crate) fn hand_over(store: &Store, users: &[auth::User], from: &str, to: &str) -> io::Result<Handed> {
    let (all, aside) = theirs_or_aside(store, from)?;
    let (theirs, mut handed, others) = sure(|| {
        let mut rights = Rights::new(store, users, from, to)?;
        let (theirs, handed) = rights.theirs(all);
        let (to, others): (Vec<String>, Vec<String>) = users.iter().map(|u| u.username.clone()).partition(|u| u == to);
        let mut lists = edited(store, &others, |al| {
            let mut changed = false;
            for (f, who) in al.get_mut("added").and_then(Value::as_object_mut).into_iter().flatten() {
                if who.as_str() == Some(from) && rights.own(f) {
                    *who = json!(rights.to);
                    changed = true;
                }
            }
            changed | drop_member(al, from) | drop_adder(al, from)
        })?;
        lists.extend(edited(store, &to, |al| drop_member(al, from) | drop_adder(al, from))?);
        Ok((theirs, handed, lists))
    })?;
    save_lists(store, others)?;
    let path = albums::path_for(store, from);
    if !theirs.is_empty() {
        if to.is_empty() {
            return Err(io::Error::other("There is no owner to give their albums to."));
        }
        let key = |al: &Value| (al["id"].clone(), al["created"].clone());
        let mut had = Vec::new();
        for who in users.iter().filter(|u| u.username != from) {
            had.extend(list(store, &who.username)?.iter().map(key));
        }
        let mut all = list(store, to)?;
        all.extend(theirs.into_iter().filter(|al| !had.contains(&key(al))));
        store.save_json(&albums::path_for(store, to), &json!({ "albums": all }))?;
        println!("The albums of {from:?} are {to:?}'s now: {}, without {} picture(s).", handed.albums, handed.left_out);
        #[cfg(test)]
        crate::store::crash_point();
    }
    if let Some(aside) = aside {
        std::fs::rename(&path, &aside)?;
        handed.aside = Some(file_name(&aside));
        crate::log::note(store, &format!("the album list of {from:?} is damaged: put aside as {:?}", file_name(&aside)));
    }
    crate::kept_by_name::gone(&path)?;
    Ok(handed)
}

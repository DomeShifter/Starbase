//! Card 694: the albums of an account that is gone go to the owner who gets its files. They can
//! stop at any point and be handed over again: nothing of theirs is deleted before it is saved with
//! the new owner, and an album somebody has already is not given twice.

use std::collections::{HashMap, HashSet};
use std::io;

use serde_json::{Value, json};

use super::albums::{self, files_of};
use super::shared_albums::{drop_adder, drop_member, edited, save_lists};
use crate::photolink::Handed;
use crate::sharing::Access;
use crate::store::{Store, failed_reads};
use crate::{auth, spaces};

/// Which pictures of `from`'s albums `to` gets with them.
struct Rights<'a> {
    store: &'a Store,
    from: &'a str,
    to: &'a str,
    users: &'a [auth::User],
    paths: HashMap<String, String>,
    locked: HashMap<String, String>,
    accs: HashMap<String, Option<Access>>,
}

impl<'a> Rights<'a> {
    fn new(store: &'a Store, users: &'a [auth::User], from: &'a str, to: &'a str) -> io::Result<Rights<'a>> {
        crate::kept_by_name::whole(store, "index.json")?;
        let (_, ids) = store.read_whole("index.json")?;
        let paths = ids.into_iter().filter_map(|(id, p)| Some((id, p.as_str()?.to_string()))).collect();
        let locked = super::locked::all(store)?;
        Ok(Rights { store, from, to, users, paths, locked, accs: HashMap::new() })
    }

    /// Whether `file` is one of `from`'s own: in their folder, wherever that is by now.
    fn own(&self, file: &str) -> bool {
        let Some(path) = self.paths.get(file).filter(|p| !crate::mounts::private_path(p)) else { return false };
        let mut parts = path.split('/');
        let (space, folder) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        space == self.from
            || self.users.iter().any(|u| u.owner && u.username == space)
                && folder.strip_prefix(&format!("Removed – {}", self.from)).is_some_and(|n| n.is_empty() || n.starts_with(" ("))
    }

    /// Whether `who` may open `file`, and whether they may pass it on to everyone in an album.
    fn may(&mut self, who: &str, file: &str) -> (bool, bool) {
        let (store, users, from) = (self.store, self.users, self.from);
        let acc = self.accs.entry(who.to_string()).or_insert_with(|| {
            let gone = || auth::User { username: who.into(), name: String::new(), colour: String::new(), owner: false, id: String::new() };
            // `from` as they were: their shares are still there.
            let user = users.iter().find(|u| u.username == who).cloned().or_else(|| (who == from).then(gone))?;
            Some(Access::new(store, true, Some(&user)))
        });
        let Some(acc) = acc else { return (false, false) };
        let opens = albums::openable(store, acc, file).is_some();
        (opens, opens && acc.may_pass_on(file))
    }

    /// Whether `file` stays in the album `al`. If not: whether it showed there until now.
    fn stays(&mut self, al: &Value, file: &str) -> Result<(), bool> {
        // In a Bin or in somebody's Locked: it shows to nobody, and comes back to the album as in any other.
        if !self.paths.contains_key(file) || self.locked.contains_key(file) || self.own(file) {
            return Ok(());
        }
        let adder = al["added"][file].as_str().filter(|w| *w != self.from).map(str::to_string);
        if adder.is_some_and(|who| self.may(&who, file).0) {
            return Ok(());
        }
        let (showed, passed_on) = self.may(self.from, file);
        if passed_on && self.may(self.to, file).1 { Ok(()) } else { Err(showed) }
    }

    /// `from`'s albums as `to` gets them.
    fn theirs(&mut self) -> io::Result<(Vec<Value>, Handed)> {
        let mut all = list(self.store, self.from)?;
        let mut handed = Handed { albums: all.len(), left_out: 0 };
        for al in &mut all {
            let mut out = HashSet::new();
            for f in files_of(al) {
                if let Err(showed) = self.stays(al, &f) {
                    handed.left_out += usize::from(showed);
                    out.insert(f);
                }
            }
            if let Some(files) = al["files"].as_array_mut() {
                files.retain(|f| !f.as_str().is_some_and(|f| out.contains(f)));
            }
            if let Some(added) = al.get_mut("added").and_then(Value::as_object_mut) {
                added.retain(|f, _| !out.contains(f));
            }
            drop_adder(al, self.from);
            drop_member(al, self.to);
        }
        Ok((all, handed))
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

/// What [`hand_over`] would do now.
pub(crate) fn preview(store: &Store, from: &str, to: &str) -> io::Result<Handed> {
    sure(|| Ok(Rights::new(store, &auth::users(store), from, to)?.theirs()?.1))
}

/// After `from`'s account is removed, while what was shared with them is still known: their albums
/// go to `to`, and in other people's albums `to` stands for them as the one who put in the pictures
/// from their folder. Nothing in anybody's albums names them any more.
/// `users`: everybody who has an account. Call under the store lock.
pub(crate) fn hand_over(store: &Store, users: &[auth::User], from: &str, to: &str) -> io::Result<Handed> {
    let (theirs, handed, others) = sure(|| {
        let mut rights = Rights::new(store, users, from, to)?;
        let (theirs, handed) = rights.theirs()?;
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
    crate::kept_by_name::gone(&path)?;
    Ok(handed)
}

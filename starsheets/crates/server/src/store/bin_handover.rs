//! Card 694: the Bin of an account that is gone goes into the Bin of the owner who gets its files.
//! It can stop at any point and be done again: the old record says where its item goes, and is
//! dropped last.

use super::*;

/// What stayed ([`in_words`]), and whose Bins got the rest.
pub(crate) type HandedOver = (Vec<String>, BTreeSet<String>);

/// In a record whose item is on its way: the key of its new record.
const GOES_TO: &str = "goes_to";

fn there(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// The file a record is of; none for a folder.
fn file_of(rec: &Value) -> Option<&str> {
    rec["files"][""].as_str()
}

/// Items of a Bin as a message or a log may give them, from their name or path and their record:
/// those from somebody's Locked only by their number, after the others.
pub(crate) fn in_words<'a>(store: &Store, items: impl Iterator<Item = (String, &'a Value)>) -> Vec<String> {
    let locked = |(name, rec): &(String, &Value)| file_of(rec).is_some_and(|id| crate::photolink::may_be_locked(store, id, name));
    let (hidden, open): (Vec<_>, Vec<_>) = items.partition(locked);
    let mut words: Vec<String> = open.into_iter().map(|(name, _)| name).collect();
    match hidden.len() {
        0 => {}
        1 => words.push("a locked picture".into()),
        n => words.push(format!("{n} locked pictures")),
    }
    words
}

impl Store {
    /// Everything in the Bin of `from` goes into the Bin of `to`, under free names. `folder` is where
    /// the files of `from` go: Restore puts an item there. What can't move stays, with its record.
    /// Call under the store lock.
    pub(crate) fn hand_over_bin(&self, from: &str, to: &str, folder: &str) -> io::Result<HandedOver> {
        let listing = self.list_space_bins(from);
        if let Some((_, why)) = listing.unavailable.first() {
            return Err(io::Error::other(format!("Their Bin can't be read ({why}).")));
        }
        let (path, mut bins) = self.read_whole("bin.json")?;
        // Whatever has no record yet gets one.
        let (items, _) = self.bin_tidy(from, &mut bins, now() as i64, &listing);
        let theirs: Vec<String> = bins.keys().filter_map(|k| k.strip_prefix(&format!("{from}/"))).map(str::to_string).collect();
        if theirs.is_empty() && listing.tombs.is_empty() {
            return Ok(Default::default());
        }
        let locked = crate::photolink::locked_owners(self)?;
        let (old, new) = (self.bin(from), self.plain_bin(&format!("{to}/.bin"))?);
        let mut moves = Vec::new();
        for name in &theirs {
            let mut rec = bins[&self.bin_key(from, name)].clone();
            if rec.get("restoring").is_some() {
                let name = in_words(self, [(name.clone(), &rec)].into_iter()).concat();
                return Err(io::Error::other(format!("\u{201c}{name}\u{201d} is being put back from their Bin. Try again when that is done.")));
            }
            // By now something else can have that name there.
            let same = |other: &Value| ["deleted", "files", "folders"].iter().all(|k| other[*k] == rec[*k]);
            let begun = rec[GOES_TO].as_str().filter(|k| bins.get(*k).is_some_and(same)).map(str::to_string);
            let key = match begun {
                Some(key) => key,
                // Its item is gone: only the record is left, which goes too.
                None if !items.contains_key(name) => continue,
                None => {
                    let (mut stem, ext) = if old.join(name).is_dir() { (name.clone(), String::new()) } else { splitext(name) };
                    // From somebody's Locked: under a neutral name.
                    let hidden = file_of(&rec).is_some_and(|id| locked.contains_key(id));
                    if hidden {
                        stem = "A locked picture".into();
                    }
                    let free = (1..).map(|n| numbered(&stem, n, &ext)).find(|n| !self.name_taken(to, &new, n, &bins)).unwrap_or_default();
                    let key = self.bin_key(to, &free);
                    bins[&self.bin_key(from, name)][GOES_TO] = json!(key);
                    let was = rec["original"].as_str().unwrap_or(name);
                    let rest = was.strip_prefix(&format!("{from}/")).filter(|_| !crate::mounts::private_path(was));
                    let mut place = rest.map_or_else(|| base_of(was), str::to_string);
                    if hidden {
                        place = join(&parent_of(&place), &format!("{stem}{ext}"));
                    }
                    rec["original"] = json!(join(folder, &place));
                    rec["bin"] = json!(format!("{to}/.bin"));
                    bins.insert(key.clone(), rec);
                    key
                }
            };
            moves.push((name, key));
        }
        self.save_json(&path, &Value::Object(bins.clone()))?;
        #[cfg(test)]
        crash_point();
        let (mut stay, mut got) = HandedOver::default();
        for (name, key) in moves {
            let Some((space, as_)) = key.split_once('/') else { continue };
            if let Err(e) = move_item(&old, name, &self.bin(space), as_) {
                let rec = bins.remove(&key).unwrap_or_default();
                let told = in_words(self, [(name.clone(), &rec)].into_iter()).concat();
                eprintln!("bin: {told:?} of {from:?} can't go into the Bin of {space:?}: {e}");
                if let Some(rec) = bins.get_mut(&self.bin_key(from, name)).and_then(Value::as_object_mut) {
                    rec.remove(GOES_TO);
                }
                stay.push(name.clone());
            } else {
                got.insert(space.to_string());
            }
            #[cfg(test)]
            crash_point();
        }
        for t in &listing.tombs {
            // Being deleted: finished from the other Bin.
            let _ = t.file_name().map(|n| fs::rename(t, new.join(n)));
        }
        for dir in [old.join(".sidecars"), new.join(".sidecars"), old.clone(), new] {
            if dir.is_dir() {
                sync_dir(&dir);
            }
        }
        #[cfg(test)]
        crash_point();
        bins.retain(|k, _| k.strip_prefix(&format!("{from}/")).is_none_or(|n| stay.iter().any(|s| s == n)));
        let told = in_words(self, bins.iter().filter_map(|(k, rec)| Some((k.strip_prefix(&format!("{from}/"))?.to_string(), rec))));
        self.save_json(&path, &Value::Object(bins))?;
        // If it isn't empty, what is in it goes with the folder.
        let _ = fs::remove_dir(old.join(".sidecars"));
        let _ = fs::remove_dir(&old);
        Ok((told, got))
    }
}

/// One item with its .xmp, or neither. What went before a stop is not there any more.
fn move_item(old: &Path, name: &str, new: &Path, as_: &str) -> io::Result<()> {
    let (src, dst) = (old.join(name), new.join(as_));
    if there(&src) {
        if there(&dst) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(&src, &dst)?;
    }
    #[cfg(test)]
    crash_point();
    let (side, to) = (binned_sidecar(old, name), binned_sidecar(new, as_));
    if !there(&side) {
        return Ok(());
    }
    let done = fs::create_dir_all(new.join(".sidecars")).and_then(|()| fs::rename(&side, &to));
    if done.is_err()
        && there(&dst)
        && let Err(e) = back(&dst, &src)
    {
        // It is in the new Bin, so that is where its record belongs.
        eprintln!("bin: something went into the Bin of the new owner without its .xmp, and can't go back: {e}");
        return Ok(());
    }
    done
}

#[cfg(test)]
thread_local! {
    /// Nothing can go back, for what this thread moves.
    pub(crate) static NO_WAY_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn back(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if NO_WAY_BACK.get() {
        return Err(io::Error::other("no way back (test)"));
    }
    fs::rename(from, to)
}

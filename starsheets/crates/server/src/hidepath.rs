//! Card 252 (privacy): a folder or file shared with someone never tells them the owner's folders
//! above it, or the owner's account folder. Inside the server every path stays the real one
//! (`ada/Private/Holiday 2026/...`); at the edge of the API, for a signed-in person who is not
//! the server's owner, each shared item's real path is swapped for a stand-in that carries only
//! the shared folder's own id and name (`~<folder id>/Holiday 2026/...`). A file shared on its
//! own sits under `~<id>` (no folder name at all). Anything the browser sends back with a
//! stand-in in it (a folder to list, open, zip, move into) is swapped back before the request is
//! handled, so every route works as before and checks access on the real path. Anyone who sees the
//! real path anyway gets the answers exactly as before; so does the server's owner, but for the
//! folders of shared drives they are not in, which are blanked for them too (card 407, D7).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::http::Uri;

use crate::sharing::Access;
use crate::store::Store;

/// What one person may be shown of other people's paths. An ALLOW-LIST (review round 5): a
/// path in another account's space is shown only through a stand-in (inside something shared
/// with them), or as it is when they reach it another way (a server folder given to them);
/// anything else (a sibling of the share, the folders above it, a move's destination elsewhere)
/// is blanked in a path field, left out as a key, and worded "a folder outside the share" in
/// the server's own text.
pub struct Aliases {
    /// (real path, stand-in), longest real path first.
    pairs: Vec<(String, String)>,
    /// Who is asking: their own space is shown as it is.
    me: String,
    /// Every other account, every other top folder (shared drives I'm not in too) and the space of
    /// every shared item: a path starting `<name>/` is someone else's and must pass the allow-list.
    /// A shared drive I'm not in counts even when it is missing here ([`Aliases::is_other`]).
    others: HashSet<String>,
    /// Files shared on their own, by real path (their folder isn't reachable, the file is).
    files: HashSet<String>,
    /// Real path -> its place in `pairs`, so one path is looked up, not compared with every share.
    by_real: HashMap<String, usize>,
    /// The person's whole view, for server folders given to them (None in unit tests).
    reach: Option<Arc<Access>>,
    /// The server's owner: their view, read only when an answer names a shared drive (most never
    /// do, and it is their every request).
    owner: Option<OwnerView>,
    /// The server's files, to look a folder up by name in a text (None in unit tests).
    store: Option<Store>,
}

struct OwnerView {
    user: crate::auth::User,
    access: std::sync::OnceLock<Arc<Access>>,
}

/// What a path this person can't reach is called in the server's own words.
pub const OUTSIDE: &str = "a folder outside the share";

/// FNV-1a: a stand-in that never changes between restarts, for a folder without an id.
fn stable_hash(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn folder_token(a: &Access, real: &str) -> String {
    let id = a.folder_ids.get(real).filter(|id| !id.is_empty() && !id.contains('/')).cloned().unwrap_or_else(|| stable_hash(real));
    format!("~{id}")
}

impl Aliases {
    /// `pairs`: longest real path first. `others`: account and top folder names (no `/` in one).
    fn new(
        pairs: Vec<(String, String)>,
        me: String,
        others: impl IntoIterator<Item = String>,
        files: impl IntoIterator<Item = String>,
        reach: Option<Arc<Access>>,
    ) -> Aliases {
        let mut by_real = HashMap::with_capacity(pairs.len());
        for (i, (real, _)) in pairs.iter().enumerate() {
            by_real.entry(real.clone()).or_insert(i);
        }
        Aliases { pairs, me, others: others.into_iter().collect(), files: files.into_iter().collect(), by_real, reach, owner: None, store: None }
    }

    /// None: nothing to hide for this person (the server's owner, sign-in off, or nobody else
    /// on the server). `accounts`: every account's name.
    pub fn for_access(a: &Arc<Access>, accounts: &[String]) -> Option<Aliases> {
        if a.admin() {
            return None;
        }
        let me = a.user.as_ref().map(|u| u.username.clone()).filter(|m| !m.is_empty())?;
        let (folders, files) = a.reachable_roots();
        let mut pairs: Vec<(String, String)> = Vec::new();
        for real in &folders {
            let name = real.rsplit('/').next().unwrap_or(real);
            pairs.push((real.clone(), format!("{}/{name}", folder_token(a, real))));
        }
        for id in &files {
            let Some(path) = a.file_paths.get(id) else { continue };
            let parent = crate::store::parent_of(path);
            // A file right in someone's own folder: their account name is already shown as
            // "From ada", and swapping every "ada" would break those.
            if !parent.contains('/') || folders.iter().any(|f| parent == *f || parent.starts_with(&format!("{f}/"))) {
                continue;
            }
            if !pairs.iter().any(|(r, _)| *r == parent) {
                pairs.push((parent.clone(), folder_token(a, &parent)));
            }
        }
        pairs.sort_by(|x, y| y.0.len().cmp(&x.0.len()).then_with(|| x.0.cmp(&y.0)));
        let others: HashSet<String> = accounts
            .iter()
            .map(String::as_str)
            .chain(pairs.iter().map(|(real, _)| crate::store::space_of(real)))
            .filter(|name| !name.is_empty() && *name != me)
            // A drive I'm in shows whole, so its paths need no search (nor a rewrite) at all.
            .filter(|name| !(a.in_drive(name) && a.folder_listed(name)))
            .map(str::to_string)
            .collect();
        if pairs.is_empty() && others.is_empty() {
            return None;
        }
        let files: Vec<String> = files.iter().filter_map(|id| a.file_paths.get(id).cloned()).collect();
        Some(Aliases::new(pairs, me, others, files, Some(a.clone())))
    }

    pub fn for_user(store: &Store, user: &crate::auth::User) -> Option<Aliases> {
        let mut accounts: Vec<String> = crate::auth::users(store).into_iter().map(|u| u.username).collect();
        // A top-level folder that is not an account's space (a shared drive, card 303, or the folder
        // of an account that was removed) is someone else's too: hidden unless reachable.
        // The list is folder id -> path; each top name is kept once, so the server's thousands of
        // folders add only a handful of names to look for (card 407).
        let folders = store.folder_index();
        let mut tops: HashSet<&str> = HashSet::new();
        for path in folders.values() {
            let top = crate::store::space_of(path);
            if !top.is_empty() && tops.insert(top) {
                accounts.push(top.to_string());
            }
        }
        let shares = Self::for_access(&Access::cached(store, true, Some(user), false), &accounts)?;
        Some(Aliases { store: Some(same_store(store)), ..shares })
    }

    /// What is hidden from this signed-in person, the server's owner too: the last step of every
    /// answer to them.
    pub fn for_person(store: &Store, user: &crate::auth::User) -> Aliases {
        // The owner first: their answers need no list of names, so none is made.
        let shares = if user.owner { None } else { Self::for_user(store, user) };
        shares.unwrap_or_else(|| Self::drives_only(store, user))
    }

    /// For the server's owner, who sees every real path: hides only the folders of shared drives
    /// they are not in (D7, card 303).
    fn drives_only(store: &Store, user: &crate::auth::User) -> Aliases {
        let owner = OwnerView { user: user.clone(), access: std::sync::OnceLock::new() };
        Aliases { owner: Some(owner), store: Some(same_store(store)), ..Aliases::new(vec![], user.username.clone(), vec![], vec![], None) }
    }

    fn view(&self) -> Option<&Arc<Access>> {
        let owner = self.owner.as_ref().zip(self.store.as_ref());
        let late = owner.map(|(o, store)| o.access.get_or_init(|| Access::cached(store, true, Some(&o.user), false)));
        self.reach.as_ref().or(late)
    }

    /// `space` (the first piece of a path) is not this person's. A shared drive is judged by its
    /// name alone, so one the folder list doesn't hold (new, deleted, or its disk away) is still
    /// hidden from everyone not known to be in it.
    fn is_other(&self, space: &str) -> bool {
        self.others.contains(space) || (drive_name(space) && !self.in_that_drive(space))
    }

    fn in_that_drive(&self, space: &str) -> bool {
        self.view().is_some_and(|a| a.folder_listed(space))
    }

    /// A path the browser sent: a stand-in (or something inside one) back to the real path.
    pub fn to_real(&self, s: &str) -> Option<String> {
        if !s.starts_with('~') {
            return None;
        }
        let mut by_alias: Vec<&(String, String)> = self.pairs.iter().collect();
        by_alias.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
        by_alias.into_iter().find_map(|(real, alias)| {
            if s == alias {
                Some(real.clone())
            } else {
                s.strip_prefix(alias.as_str()).and_then(|rest| rest.strip_prefix('/')).map(|rest| format!("{real}/{rest}"))
            }
        })
    }

    /// A real path as this person is shown it: the stand-in (or something inside one).
    pub fn to_shown(&self, s: &str) -> Option<String> {
        if self.in_a_closed_drive(s) {
            return None;
        }
        // `s` itself, then each folder above it: the longest shared real path wins, as in `pairs`.
        std::iter::once(s.len()).chain(s.rmatch_indices('/').map(|(k, _)| k)).find_map(|k| {
            step();
            self.by_real.get(&s[..k]).map(|&i| format!("{}{}", self.pairs[i].1, &s[k..]))
        })
    }

    /// True: `s` is a path in someone else's space that this person may NOT be shown: no
    /// stand-in covers it, it isn't a file shared with them on its own, and they don't reach it
    /// another way. Everything not proven reachable is refused (an allow-list).
    ///
    /// Also true outside every space (a second copy of the files beside the one in use:
    /// `Elsewhere/+<id>/Plans`) when ANY piece is a shared drive they are not in. Not inside a place
    /// that is theirs or shared with them, nor (for the server's owner, who sees everyone's files) in
    /// any account's space: `ann/+202612` is a folder ann named, and a blank would only lose it.
    fn is_hidden(&self, s: &str) -> bool {
        if s.starts_with('~') || !s.contains('/') {
            return false;
        }
        let space = crate::store::space_of(s);
        step();
        if space == self.me {
            return false;
        }
        // Before what is shared: a share of a folder above does not reach into a drive's part.
        if self.in_a_closed_drive(s) {
            return true;
        }
        if self.is_other(space) {
            return !self.reachable(s);
        }
        may_hold_a_drive(s) && self.view().is_none()
    }

    /// The access rule itself, on the view this answer already has (nothing is read per path).
    fn in_a_closed_drive(&self, s: &str) -> bool {
        may_hold_a_drive(s) && self.view().is_some_and(|a| a.unseen_drive(s).is_some())
    }

    /// `s` (someone else's path) lies inside something this person can reach.
    fn reachable(&self, s: &str) -> bool {
        self.to_shown(s).is_some() || self.files.contains(s) || self.view().is_some_and(|a| a.folder_listed(s))
    }

    /// A path as this person is shown it: its stand-in, `""` when they may not see it, None
    /// when it is shown as it is (for a header such as the file's folder).
    pub fn shown_path(&self, s: &str) -> Option<String> {
        self.to_shown(s).or_else(|| self.is_hidden(s).then(String::new))
    }

    /// A request's address with every stand-in in its path parameters swapped back: only the
    /// values of [`INBOUND_KEYS`], never a name, search text or any other free text, and never
    /// the address's own pieces (ids, version names). Several folders in one value (a zip) come
    /// one per line.
    pub fn inbound_uri(&self, uri: &Uri) -> Option<Uri> {
        let query = uri.query().unwrap_or("");
        if !query.contains('~') && !query.contains("%7E") && !query.contains("%7e") {
            return None;
        }
        let mut changed = false;
        let mut q = form_urlencoded::Serializer::new(String::new());
        for (k, v) in form_urlencoded::parse(query.as_bytes()) {
            if !INBOUND_KEYS.contains(&k.as_ref()) {
                q.append_pair(&k, &v);
                continue;
            }
            let lines: Vec<String> = v
                .split('\n')
                .map(|line| match self.to_real(line) {
                    Some(real) => {
                        changed = true;
                        real
                    }
                    None => line.to_string(),
                })
                .collect();
            q.append_pair(&k, &lines.join("\n"));
        }
        if !changed {
            return None;
        }
        let q = q.finish();
        let pq = if q.is_empty() { uri.path().to_string() } else { format!("{}?{q}", uri.path()) };
        pq.parse::<Uri>().ok()
    }

    /// A JSON body the browser sent: stand-ins swapped back only in path FIELDS (the values of
    /// [`INBOUND_KEYS`], and the keys of a map under one), never in names, comments or any other
    /// text. None: nothing changed (or not JSON), so the body is passed on as it came.
    pub fn inbound_json(&self, body: &[u8]) -> Option<Vec<u8>> {
        if !body.contains(&b'~') {
            return None;
        }
        let mut v: serde_json::Value = serde_json::from_slice(body).ok()?;
        self.walk_in(&mut v, false).then(|| serde_json::to_vec(&v).ok()).flatten()
    }

    /// Inbound swaps in place; `path` = this value sits under a path key. True if anything changed.
    fn walk_in(&self, v: &mut serde_json::Value, path: bool) -> bool {
        use serde_json::Value;
        match v {
            Value::String(s) if path => match self.to_real(s) {
                Some(n) => {
                    *s = n;
                    true
                }
                None => false,
            },
            Value::Array(items) => items.iter_mut().fold(false, |ch, x| self.walk_in(x, path) | ch),
            Value::Object(map) => {
                let mut changed = false;
                if path && map.keys().any(|k| self.to_real(k).is_some()) {
                    let old = std::mem::take(map);
                    for (k, x) in old {
                        let k = self.to_real(&k).unwrap_or(k);
                        map.insert(k, x);
                    }
                    changed = true;
                }
                for (k, x) in map.iter_mut() {
                    changed |= self.walk_in(x, INBOUND_KEYS.contains(&k.as_str()));
                }
                changed
            }
            _ => false,
        }
    }

    /// The server's own words (an error, a live message, a header): every real path swapped for
    /// its stand-in wherever it appears, whatever follows it. Only for text the server wrote,
    /// never for people's own text. One pass, longest real path first at each place.
    pub fn outbound_text(&self, s: &str) -> Option<String> {
        if !self.names_any(s.as_bytes(), str::to_string) {
            return None;
        }
        let mut out = String::with_capacity(s.len());
        let mut changed = false;
        let mut i = 0;
        while i < s.len() {
            // Only a whole path: `bob/Team` never matches inside `bob/Team2` or `xbob/Team`.
            let starts_word = !s[..i].chars().next_back().is_some_and(word);
            if let Some((real, alias)) = self.pairs.iter().find(|(real, _)| {
                starts_word
                    && !real.is_empty()
                    && s[i..].starts_with(real.as_str())
                    && !s[i + real.len()..].starts_with(word)
                    && !self.a_longer_name(&s[i..], real)
            }) {
                out.push_str(alias);
                i += real.len();
                changed = true;
            } else if starts_word && let Some(len) = self.other_path_at(&s[i..]) {
                // Someone else's path no stand-in covers: shown only if reachable, else worded.
                let p = &s[i..i + len];
                if self.reachable_in_text(p) {
                    out.push_str(p);
                } else {
                    out.push_str(OUTSIDE);
                    changed = true;
                }
                i += len;
            } else {
                let c = s[i..].chars().next().unwrap_or('\0');
                out.push(c);
                i += c.len_utf8().max(1);
            }
        }
        changed.then_some(out)
    }

    /// The length of someone else's path at the start of `s` (`ada/...`), up to where the
    /// server's sentence goes on: a quote, a line end, or ": ", ". ", ", ", "; ", " (", and a
    /// full stop at the very end. Never 0: those marks are looked for after the space's own name,
    /// which may hold one itself (a top folder named `'old`). None: `s` doesn't start with someone
    /// else's space. A folder the server knows is passed whole first: its own name may hold one of
    /// those marks (`Plans, May`).
    fn other_path_at(&self, s: &str) -> Option<usize> {
        step();
        let (space, rest) = s.split_once('/').filter(|(space, _)| self.is_other(space))?;
        let known = self.known_folder_at(s);
        let start = known.max(space.len() + 1);
        let rest = s.get(start..).unwrap_or(rest);
        let mut end = s.len();
        for stop in ["\"", "'", "`", "\n", "\r", ": ", ". ", ", ", "; ", " ("] {
            if let Some(k) = rest.find(stop) {
                end = end.min(start + k);
            }
        }
        if end == s.len() && rest.ends_with('.') {
            end -= 1;
        }
        Some(end)
    }

    /// The length of the longest folder on the server that `s` starts with; 0 = none.
    fn known_folder_at(&self, s: &str) -> usize {
        let whole = |p: &&String| s.strip_prefix(p.as_str()).is_some_and(|rest| !rest.starts_with(word));
        self.store.as_ref().map_or(0, |store| store.folder_index().values().filter(whole).map(String::len).max().unwrap_or(0))
    }

    /// `s` starts with the shared folder `real`, but names another one whose name goes on:
    /// `ada/Plans, May` where only `ada/Plans` is shared.
    fn a_longer_name(&self, s: &str, real: &str) -> bool {
        let rest = &s[real.len()..];
        !rest.is_empty() && !rest.starts_with('/') && self.known_folder_at(s) > real.len()
    }

    /// A path found in the server's words (its end is a guess): reachable if it, or a folder
    /// it starts with, is.
    fn reachable_in_text(&self, p: &str) -> bool {
        self.reachable(p) || p.match_indices('/').skip(1).any(|(k, _)| self.reachable(&p[..k]))
    }

    /// A JSON answer: only path FIELDS are swapped (see [`PATH_KEYS`]: the whole value or its
    /// leading path), every object key that is a path (a map of folder -> role), and the
    /// server's own `error` and `message` text (no answer uses `message` for people's text). People's own text (names, comments, search snippets) is never
    /// touched. A body that isn't JSON is left as it is (text answers are not rewritten: the only
    /// ones are file previews, which show the file's own content). None: nothing changed, so the
    /// body is sent as it came, without a copy.
    pub fn outbound(&self, body: &[u8]) -> Option<Vec<u8>> {
        // Cheap test first: most answers name none of the shared paths.
        if !self.names_any(body, json_text) {
            return None;
        }
        let mut v: serde_json::Value = serde_json::from_slice(body).ok()?;
        self.walk(&mut v, false, false).then(|| serde_json::to_vec(&v).ok()).flatten()
    }

    /// True: `hay` holds a shared real path, or `<name>/` of someone else's space, each written as
    /// `text` writes it. One pass over `hay` whatever the number of accounts and shares (card
    /// 391): at each `/`, the bytes before it are followed back only while some name still ends
    /// that way. A shared drive I'm not in counts too, whether or not `others` holds it.
    fn names_any(&self, hay: &[u8], text: fn(&str) -> String) -> bool {
        // A shared path inside one of `others` holds `<name>/` itself, so the pass below finds it.
        // Only the rest (a whole top folder shared, a real path without a `/`) is searched by name.
        let alone = self.pairs.iter().filter(|(real, _)| !real.contains('/') || !self.others.contains(crate::store::space_of(real)));
        for (real, _) in alone {
            step();
            let real = text(real);
            if !real.is_empty() && memchr::memmem::find(hay, real.as_bytes()).is_some() {
                return true;
            }
        }
        // A shared drive I'm not in, by its own form (`+<id>/`), whoever asks: few answers hold a `+`.
        if memchr::memchr_iter(b'+', hay).any(|at| drive_at(&hay[at..]).is_some_and(|space| !self.in_that_drive(space))) {
            return true;
        }
        if self.others.is_empty() {
            return false;
        }
        let mut slashes = memchr::memchr_iter(b'/', hay).peekable();
        if slashes.peek().is_none() {
            return false;
        }
        let names: Vec<String> = self.others.iter().map(|o| text(o)).collect();
        // Every ending of every name; true = the whole name.
        let mut endings: HashMap<&[u8], bool> = HashMap::new();
        for name in names.iter().map(String::as_bytes) {
            for k in 0..name.len() {
                *endings.entry(&name[k..]).or_default() |= k == 0;
            }
        }
        slashes.any(|end| {
            for start in (0..end).rev() {
                step();
                match endings.get(&hay[start..end]) {
                    Some(true) => return true,
                    Some(false) => {}
                    None => return false,
                }
            }
            false
        })
    }

    /// Swaps in place; `path` = this value sits under a path key; `values` = this value is a map
    /// whose values are paths (see [`PATH_MAPS`]). A path value or key in someone else's space
    /// that this person can't reach is blanked (a value) or left out (a key). True if anything
    /// changed.
    fn walk(&self, v: &mut serde_json::Value, path: bool, values: bool) -> bool {
        use serde_json::Value;
        match v {
            Value::String(s) if path => match self.to_shown(s) {
                Some(n) => {
                    *s = n;
                    true
                }
                None if self.is_hidden(s) => {
                    s.clear();
                    true
                }
                None => false,
            },
            Value::Array(items) => items.iter_mut().fold(false, |ch, x| self.walk(x, path, false) | ch),
            Value::Object(map) => {
                let mut changed = false;
                if map.keys().any(|k| self.to_shown(k).is_some() || self.is_hidden(k)) {
                    let old = std::mem::take(map);
                    for (k, x) in old {
                        if self.is_hidden(&k) {
                            continue;
                        }
                        let k = self.to_shown(&k).unwrap_or(k);
                        map.insert(k, x);
                    }
                    changed = true;
                }
                for (k, x) in map.iter_mut() {
                    if k == "error" || k == "message" {
                        match x {
                            Value::String(s) => {
                                if let Some(n) = self.outbound_text(s) {
                                    *s = n;
                                    changed = true;
                                }
                            }
                            other => changed |= self.walk(other, false, false),
                        }
                    } else {
                        changed |= self.walk(x, values || PATH_KEYS.contains(&k.as_str()), PATH_MAPS.contains(&k.as_str()));
                    }
                }
                changed
            }
            _ => false,
        }
    }
}

/// The JSON fields whose value is a map of path -> path: `moving` (what is moving -> the folder
/// it is going to). Their keys are swapped like every key; their values as paths too.
pub const PATH_MAPS: &[&str] = &["moving"];

/// The JSON fields whose values are paths (or lists of paths) in the server's answers: a
/// file's or photo's folder, folder lists, the shared roots, move/copy/zip from/to/into,
/// mounts and library folders. Anything else (names, text, snippets, comments) is the
/// person's own words and is never rewritten.
pub const PATH_KEYS: &[&str] = &[
    "folder",
    "folders",
    "extra_folders",
    "synced_folders",
    "path",
    "paths",
    "library_paths",
    "dir",
    "dirs",
    "linkdir",
    "parent",
    "dest",
    "from",
    "to",
    "into",
    "target",
    "root",
    "roots",
    "library_roots",
    "where",
    "location",
    "shared_roots",
    "original",
    "lazy",
    "lazy_failed",
];

/// The request parameters and JSON fields that carry a path the browser was shown: the answer
/// keys plus `expect` (an Undo's "it should still be at"). Only these are swapped back; a
/// stand-in typed as a name, a search or a comment is kept as the person typed it.
pub const INBOUND_KEYS: &[&str] = &[
    "folder",
    "folders",
    "extra_folders",
    "synced_folders",
    "path",
    "paths",
    "library_paths",
    "dir",
    "dirs",
    "linkdir",
    "parent",
    "dest",
    "from",
    "to",
    "into",
    "target",
    "root",
    "roots",
    "library_roots",
    "where",
    "location",
    "shared_roots",
    "original",
    "expect",
];

/// A letter of a name in a text: a path that goes on with one is another path.
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

fn same_store(store: &Store) -> Store {
    Store { root: store.root.clone(), keep: store.keep, spaces: store.spaces }
}

/// `space` is a shared drive's top folder as this server names them (`+<id>`).
fn drive_name(space: &str) -> bool {
    crate::drives::looks_like_a_drive(space)
}

/// A piece of `s` below the top reads like a shared drive's folder.
fn may_hold_a_drive(s: &str) -> bool {
    s.contains("/+") && s.split('/').skip(1).any(drive_name)
}

/// The shared drive's top folder (`+<id>`) of the path `hay` starts with, if any. Looks 34 bytes
/// ahead at most (an id has 32, then the `/`).
fn drive_at(hay: &[u8]) -> Option<&str> {
    let head = &hay[..hay.len().min(34)];
    let space = std::str::from_utf8(&head[..head.iter().position(|b| *b == b'/')?]).ok()?;
    drive_name(space).then_some(space)
}

/// How serde_json writes a string, without the quotes.
fn json_text(s: &str) -> String {
    let q = serde_json::to_string(s).unwrap_or_default();
    q[1..q.len().saturating_sub(1)].to_string()
}

/// Counts one lookup or search (tests only: `more_accounts_do_not_multiply_the_scan`).
#[inline(always)]
fn step() {
    #[cfg(test)]
    tests::STEPS.with(|n| n.set(n.get() + 1));
}

/// Card 252, live rooms: the folder a file is in, as `user` is shown it. Their own folder (and
/// everything, for the server's owner) is shown as it is; a folder reached through a share, as
/// its stand-in; any other folder (the file just left their share) not at all.
pub fn shown_folder(store: &Store, user: Option<&crate::auth::User>, folder: &str) -> String {
    let Some(u) = user else { return folder.to_string() };
    let a = Access::cached(store, true, Some(u), false);
    // Card 303 D7: a shared drive's folder shows only to its members, the server owner too.
    if a.unseen_drive(folder).is_some() {
        return String::new();
    }
    if a.in_drive(folder) || a.admin() || crate::store::space_of(folder) == u.username {
        return folder.to_string();
    }
    Aliases::for_access(&a, &[]).and_then(|x| x.to_shown(folder)).unwrap_or_default()
}

/// Card 148 x 252: a Bin place for someone who is not the Bin's owner, in the same stand-in
/// form every other reply uses (`~id/Folder/file`), never the owner's path. A place no stand-in
/// covers falls back to the bare shared-folder form (no owner or parent folders).
pub fn shown_for_bin(store: &Store, who: &str, relpath: &str) -> String {
    let user = crate::auth::users(store).into_iter().find(|u| u.username == who);
    let a = Access::cached(store, true, user.as_ref(), false);
    // The owner too keeps `shown_folder`'s rule: another account's linked folder shows only from the shared folder down.
    if crate::store::space_of(relpath) == who && !crate::mounts::private_path(relpath) {
        return relpath.to_string();
    }
    Aliases::for_access(&a, &[]).and_then(|x| x.to_shown(relpath)).unwrap_or_else(|| a.shown_folder(relpath))
}

/// Card 252, live rooms: a message's text with the owner's folders swapped for stand-ins; for the
/// server's owner, only the folders of shared drives they are not in are hidden (card 407).
pub fn shown_text(store: &Store, user: Option<&crate::auth::User>, text: &str) -> String {
    let Some(u) = user else { return text.to_string() };
    Aliases::for_person(store, u).outbound_text(text).unwrap_or_else(|| text.to_string())
}

/// Card 407 tests: servers (by root) whose OWNER is answered as before slice 2: without the last
/// step, and/or without the names left out where they are read (driveview.rs).
#[cfg(test)]
pub(crate) mod shown_whole {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{LazyLock, Mutex};

    static ON: LazyLock<Mutex<HashMap<PathBuf, (bool, bool)>>> = LazyLock::new(Default::default);

    /// The file list kept for a few seconds (listcache.rs) was made under the old setting: it goes,
    /// or the next answer would be the one from before the switch.
    pub(crate) fn set(root: &Path, last_step_off: bool, sources_off: bool) {
        ON.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf(), (last_step_off, sources_off));
        crate::listcache::folder_changed(root, "");
    }
    fn get(root: &Path) -> (bool, bool) {
        ON.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or_default()
    }
    pub(crate) fn last_step_off(root: &Path) -> bool {
        get(root).0
    }
    pub(crate) fn sources_off(root: &Path) -> bool {
        get(root).1
    }
}

#[cfg(test)]
#[path = "hidepath_tests.rs"]
mod tests;

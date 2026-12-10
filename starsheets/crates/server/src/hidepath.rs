//! Card 252 (privacy): a folder or file shared with someone never tells them the owner's folders
//! above it, or the owner's account folder. Inside the server every path stays the real one
//! (`ada/Private/Holiday 2026/...`); at the edge of the API, for a signed-in person who is not
//! the server's owner, each shared item's real path is swapped for a stand-in that carries only
//! the shared folder's own id and name (`~<folder id>/Holiday 2026/...`). A file shared on its
//! own sits under `~<id>` (no folder name at all). Anything the browser sends back with a
//! stand-in in it (a folder to list, open, zip, move into) is swapped back before the request is
//! handled, so every route works as before and checks access on the real path. The owner, and
//! anyone else who sees the real path anyway, gets the answers exactly as before.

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
    /// Every other account (and the space of every shared item): a path starting `<name>/` is
    /// someone else's and must pass the allow-list.
    others: Vec<String>,
    /// Files shared on their own, by real path (their folder isn't reachable, the file is).
    files: Vec<String>,
    /// The person's whole view, for server folders given to them (None in unit tests).
    reach: Option<Arc<Access>>,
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
        let mut others: Vec<String> = Vec::new();
        for name in accounts.iter().map(String::as_str).chain(pairs.iter().map(|(real, _)| crate::store::space_of(real))) {
            if !name.is_empty() && name != me && !others.iter().any(|o| o == name) {
                others.push(name.to_string());
            }
        }
        if pairs.is_empty() && others.is_empty() {
            return None;
        }
        let files = files.iter().filter_map(|id| a.file_paths.get(id).cloned()).collect();
        Some(Aliases { pairs, me, others, files, reach: Some(a.clone()) })
    }

    pub fn for_user(store: &Store, user: &crate::auth::User) -> Option<Aliases> {
        let mut accounts: Vec<String> = crate::auth::users(store).into_iter().map(|u| u.username).collect();
        // A top-level folder that is not an account's space (a future shared drive) is treated as
        // someone else's too: hidden unless reachable (card 303 adds drives to the allow-list).
        for path in store.folder_index().keys() {
            let top = crate::store::space_of(path);
            if !top.is_empty() && !accounts.iter().any(|a| a == top) {
                accounts.push(top.to_string());
            }
        }
        Self::for_access(&Access::cached(store, true, Some(user), false), &accounts)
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
        self.pairs.iter().find_map(|(real, alias)| {
            if s == real {
                Some(alias.clone())
            } else {
                s.strip_prefix(real.as_str()).and_then(|rest| rest.strip_prefix('/')).map(|rest| format!("{alias}/{rest}"))
            }
        })
    }

    /// True: `s` is a path in someone else's space that this person may NOT be shown: no
    /// stand-in covers it, it isn't a file shared with them on its own, and they don't reach it
    /// another way. Everything not proven reachable is refused (an allow-list).
    fn is_hidden(&self, s: &str) -> bool {
        if s.starts_with('~') || !s.contains('/') {
            return false;
        }
        let space = crate::store::space_of(s);
        if space == self.me || !self.others.iter().any(|o| o == space) {
            return false;
        }
        !self.reachable(s)
    }

    /// `s` (someone else's path) lies inside something this person can reach.
    fn reachable(&self, s: &str) -> bool {
        self.to_shown(s).is_some() || self.files.iter().any(|f| f == s) || self.reach.as_ref().is_some_and(|a| a.folder_listed(s))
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
        if !self.pairs.iter().any(|(real, _)| s.contains(real.as_str())) && !self.others.iter().any(|o| s.contains(&format!("{o}/"))) {
            return None;
        }
        let mut out = String::with_capacity(s.len());
        let mut changed = false;
        let mut i = 0;
        while i < s.len() {
            // Only a whole path: `bob/Team` never matches inside `bob/Team2` or `xbob/Team`.
            let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
            let starts_word = !s[..i].chars().next_back().is_some_and(word);
            if let Some((real, alias)) = self
                .pairs
                .iter()
                .find(|(real, _)| starts_word && s[i..].starts_with(real.as_str()) && !s[i + real.len()..].chars().next().is_some_and(word))
            {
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
    /// full stop at the very end. None: `s` doesn't start with another account's space.
    fn other_path_at(&self, s: &str) -> Option<usize> {
        self.others.iter().find(|o| s.strip_prefix(o.as_str()).is_some_and(|r| r.starts_with('/')))?;
        let mut end = s.len();
        for stop in ["\"", "'", "`", "\n", "\r", ": ", ". ", ", ", "; ", " ("] {
            if let Some(k) = s.find(stop) {
                end = end.min(k);
            }
        }
        if end == s.len() && s.ends_with('.') {
            end -= 1;
        }
        Some(end)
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
        if !self.pairs.iter().any(|(real, _)| find(body, json_text(real).as_bytes()).is_some())
            && !self.others.iter().any(|o| find(body, json_text(&format!("{o}/")).as_bytes()).is_some())
        {
            return None;
        }
        let mut v: serde_json::Value = serde_json::from_slice(body).ok()?;
        self.walk(&mut v, false, false).then(|| serde_json::to_vec(&v).ok()).flatten()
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

/// How serde_json writes a string, without the quotes.
fn json_text(s: &str) -> String {
    let q = serde_json::to_string(s).unwrap_or_default();
    q[1..q.len().saturating_sub(1)].to_string()
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Card 252, live rooms: the folder a file is in, as `user` is shown it. Their own folder (and
/// everything, for the server's owner) is shown as it is; a folder reached through a share, as
/// its stand-in; any other folder (the file just left their share) not at all.
pub fn shown_folder(store: &Store, user: Option<&crate::auth::User>, folder: &str) -> String {
    let Some(u) = user else { return folder.to_string() };
    let a = Access::cached(store, true, Some(u), false);
    // Card 303 D7: a shared drive's folder shows only to its members, the server owner too.
    if a.in_drive(folder) {
        return if a.folder_role(folder) > crate::sharing::Role::None { folder.to_string() } else { String::new() };
    }
    if a.admin() || crate::store::space_of(folder) == u.username {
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

/// Card 252, live rooms: a message's text with the owner's folders swapped for stand-ins.
pub fn shown_text(store: &Store, user: Option<&crate::auth::User>, text: &str) -> String {
    let Some(u) = user else { return text.to_string() };
    Aliases::for_user(store, u).and_then(|x| x.outbound_text(text)).unwrap_or_else(|| text.to_string())
}

#[cfg(test)]
#[path = "hidepath_tests.rs"]
mod tests;

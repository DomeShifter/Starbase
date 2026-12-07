//! Card 252 (privacy): a folder or file shared with someone never tells them the owner's folders
//! above it, or the owner's account folder. Inside the server every path stays the real one
//! (`ada/Private/Holiday 2026/...`); at the edge of the API, for a signed-in person who is not
//! the server's owner, each shared item's real path is swapped for a stand-in that carries only
//! the shared folder's own id and name (`~<folder id>/Holiday 2026/...`). A file shared on its
//! own sits under `~<id>` (no folder name at all). Anything the browser sends back with a
//! stand-in in it (a folder to list, open, zip, move into) is swapped back before the request is
//! handled, so every route works as before and checks access on the real path. The owner, and
//! anyone else who sees the real path anyway, gets the answers exactly as before.

use axum::http::Uri;

use crate::sharing::Access;
use crate::store::Store;

/// The swaps for one person: (real path, stand-in), longest real path first.
pub struct Aliases {
    pairs: Vec<(String, String)>,
}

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
    /// None: nothing to hide for this person (the server's owner, or nothing shared with them).
    pub fn for_access(a: &Access) -> Option<Aliases> {
        if a.admin() {
            return None;
        }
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
        if pairs.is_empty() {
            return None;
        }
        pairs.sort_by(|x, y| y.0.len().cmp(&x.0.len()).then_with(|| x.0.cmp(&y.0)));
        Some(Aliases { pairs })
    }

    pub fn for_user(store: &Store, user: &crate::auth::User) -> Option<Aliases> {
        Self::for_access(&Access::cached(store, true, Some(user), false))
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

    /// A request's address with every stand-in in its path pieces and query values swapped back.
    pub fn inbound_uri(&self, uri: &Uri) -> Option<Uri> {
        let path = uri.path();
        let query = uri.query().unwrap_or("");
        if !path.contains('~')
            && !path.contains("%7E")
            && !path.contains("%7e")
            && !query.contains('~')
            && !query.contains("%7E")
            && !query.contains("%7e")
        {
            return None;
        }
        let mut changed = false;
        let pieces: Vec<String> = path
            .split('/')
            .map(|seg| {
                let plain = percent_encoding::percent_decode_str(seg).decode_utf8_lossy().into_owned();
                match self.to_real(&plain) {
                    Some(real) => {
                        changed = true;
                        percent_encoding::utf8_percent_encode(&real, percent_encoding::NON_ALPHANUMERIC).to_string()
                    }
                    None => seg.to_string(),
                }
            })
            .collect();
        let mut q = form_urlencoded::Serializer::new(String::new());
        for (k, v) in form_urlencoded::parse(query.as_bytes()) {
            // Several folders at once (a zip) come one per line.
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
        let pq = if q.is_empty() { pieces.join("/") } else { format!("{}?{q}", pieces.join("/")) };
        pq.parse::<Uri>().ok()
    }

    /// A JSON body the browser sent: every string that is (or starts with) a stand-in, swapped
    /// back. Only whole strings are touched.
    pub fn inbound_json(&self, body: &[u8]) -> Option<Vec<u8>> {
        if !body.contains(&b'~') {
            return None;
        }
        let mut out = body.to_vec();
        let mut by_alias: Vec<&(String, String)> = self.pairs.iter().collect();
        by_alias.sort_by_key(|x| std::cmp::Reverse(x.1.len()));
        for (real, alias) in by_alias {
            let (a, r) = (json_text(alias), json_text(real));
            out = replace_all(&out, format!("\"{a}\"").as_bytes(), format!("\"{r}\"").as_bytes());
            out = replace_all(&out, format!("\"{a}/").as_bytes(), format!("\"{r}/").as_bytes());
        }
        (out != body).then_some(out)
    }

    /// Any answer (JSON, text, a header): every real path swapped for its stand-in.
    pub fn outbound(&self, body: &[u8]) -> Option<Vec<u8>> {
        let mut out: Option<Vec<u8>> = None;
        for (real, alias) in &self.pairs {
            for (from, to) in [(json_text(real), json_text(alias)), (real.clone(), alias.clone())] {
                let cur = out.as_deref().unwrap_or(body);
                if find(cur, from.as_bytes()).is_some() {
                    out = Some(replace_bounded(cur, from.as_bytes(), to.as_bytes()));
                }
            }
        }
        out
    }
}

/// How serde_json writes a string, without the quotes.
fn json_text(s: &str) -> String {
    let q = serde_json::to_string(s).unwrap_or_default();
    q[1..q.len().saturating_sub(1)].to_string()
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    let first = needle[0];
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        match hay[i..=hay.len() - needle.len()].iter().position(|&b| b == first) {
            Some(off) => {
                let at = i + off;
                if &hay[at..at + needle.len()] == needle {
                    return Some(at);
                }
                i = at + 1;
            }
            None => return None,
        }
    }
    None
}

/// As `replace_all`, only where the match ends the name: followed by `/`, a quote, the end, or
/// anything that cannot be inside a folder name in these answers. "Holiday 2026 old" is another
/// folder and stays as it is.
fn replace_bounded(hay: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hay.len());
    let mut rest = hay;
    while let Some(at) = find(rest, from) {
        let end = at + from.len();
        let ok = rest.get(end).is_none_or(|b| matches!(b, b'/' | b'"' | b'\\' | b';' | b'\n' | b'\r' | b'<' | b')' | b','));
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(if ok { to } else { from });
        rest = &rest[end..];
    }
    out.extend_from_slice(rest);
    out
}

fn replace_all(hay: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hay.len());
    let mut rest = hay;
    while let Some(at) = find(rest, from) {
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(to);
        rest = &rest[at + from.len()..];
    }
    out.extend_from_slice(rest);
    out
}

/// Card 252, live rooms: the folder a file is in, as `user` is shown it. Their own folder (and
/// everything, for the server's owner) is shown as it is; a folder reached through a share, as
/// its stand-in; any other folder (the file just left their share) not at all.
pub fn shown_folder(store: &Store, user: Option<&crate::auth::User>, folder: &str) -> String {
    let Some(u) = user else { return folder.to_string() };
    let a = Access::cached(store, true, Some(u), false);
    if a.admin() || crate::store::space_of(folder) == u.username {
        return folder.to_string();
    }
    Aliases::for_access(&a).and_then(|x| x.to_shown(folder)).unwrap_or_default()
}

/// Card 252, live rooms: a message's text with the owner's folders swapped for stand-ins.
pub fn shown_text(store: &Store, user: Option<&crate::auth::User>, text: &str) -> String {
    let Some(u) = user else { return text.to_string() };
    Aliases::for_user(store, u)
        .and_then(|x| x.outbound(text.as_bytes()))
        .map_or_else(|| text.to_string(), |b| String::from_utf8_lossy(&b).into_owned())
}

#[cfg(test)]
#[path = "hidepath_tests.rs"]
mod tests;

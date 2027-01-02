//! Card 310 slice 1: where a file is, in the asker's own words, for the folder icon beside every
//! app's title (`GET api/files/<id>/place`). One label function on the server, so every app and
//! both binaries say the same thing and card 252's privacy rule is kept in one place: the labels
//! are built from what this person can see, never from the real path, and each crumb's `folder`
//! is a path field that the 252 layer (hidepath.rs, `folder` is in `PATH_KEYS`) swaps for a
//! stand-in on the way out.
//!
//! | Where | Crumbs |
//! |---|---|
//! | My own space | My files › Work › 2026 |
//! | A server folder given to me | <its name in Drive> › Sub |
//! | Inside a folder shared with me | Shared with me › Holiday 2026 › Day 1 (from the shared folder down) |
//! | A file shared with me on its own | Shared with me |
//! | The server's owner, someone else's file | Ann's files › Work |

use serde_json::{Value, json};

use crate::sharing::{Access, Role};
use crate::store::{self, Store};

/// What the "Shared with me" crumb is called (Drive's own word for it).
pub const SHARED: &str = "Shared with me";
/// What a person sees when they can see the file but not change where it is.
pub const VIEW_ONLY: &str = "Only people who can change this file can move it.";
/// What everyone sees while the file's folder is being moved (card 310 §5). Never the store's own
/// text: that names the folder being moved, which may sit above a share (card 252).
pub const MOVING: &str = "Its folder is being moved; try again when that finishes.";

/// Card 318: the wording for someone who may not see what is moving (James, 10 Dec).
pub const SOMETHING_MOVING: &str = "Something is being moved. Try again when it has finished.";
/// The same while a big copy is made (card 639): its file stays where it is.
pub const SOMETHING_COPIED: &str = "Something is being copied. Try again when it has finished.";

/// The running Move or Copy a refusal is about: the real path of what it takes.
#[derive(Debug)]
pub struct Running {
    pub src: String,
    pub copy: bool,
}

/// Card 318: THE one place a "being moved" (or copied) refusal is worded. `viewer` sees today's words, naming
/// `src` as their Drive shows it, only when they may see `src` itself (their own, the server's
/// owner, sign-in off, or shared with them at or above it); otherwise, and with no viewer at all
/// (the default every store refusal starts with), [`SOMETHING_MOVING`] or [`SOMETHING_COPIED`].
pub fn moving_text(viewer: Option<&Access>, Running { src, copy }: &Running) -> String {
    let name = match viewer {
        Some(a) if a.folder_listed(src) => store::base_of(&a.shown_folder(src)),
        _ => String::new(),
    };
    match (name.is_empty(), copy) {
        (true, false) => SOMETHING_MOVING.to_string(),
        (true, true) => SOMETHING_COPIED.to_string(),
        (false, false) => format!("\u{201c}{name}\u{201d} is being moved. Try again when it has finished."),
        (false, true) => format!("\u{201c}{name}\u{201d} is being copied. Try again when it has finished."),
    }
}

/// The store's 409 for a path inside, around or the target of the running Move or Copy of `src`: safe words.
pub(crate) fn busy(src: &str, copy: bool) -> store::Bad {
    let running = Running { src: src.to_string(), copy };
    store::Bad { code: 409, msg: moving_text(None, &running), moving: Some(running) }
}

/// A refusal worded for `a`: only a "being moved" one changes (card 318).
pub fn worded_for(a: &Access, mut b: store::Bad) -> store::Bad {
    if let Some(running) = &b.moving {
        b.msg = moving_text(Some(a), running);
    }
    b
}

/// As [`worded_for`], for a request's signed-in person (the rights are only read when needed).
pub fn worded_for_user(store: &Store, auth: bool, user: Option<&crate::auth::User>, b: store::Bad) -> store::Bad {
    if b.moving.is_none() {
        return b;
    }
    worded_for(&Access::new(store, auth, user), b)
}

/// A mass move/Bin's per-file text, worded when it fails for the person who started it (`who`,
/// the job record's starter), so a name they may not see is never written into the record.
pub(crate) fn worded_for_starter(store: &Store, who: &str, b: store::Bad) -> String {
    if b.moving.is_none() {
        return b.msg;
    }
    let a = if !store.spaces || who.is_empty() { Access::new(store, false, None) } else { store.bin_access(who) };
    worded_for(&a, b).msg
}

/// One crumb: its words, and the folder it opens (None: a view, not a folder).
fn crumb(label: &str, folder: Option<&str>) -> Value {
    json!({ "label": label, "folder": folder })
}

/// The crumbs below `top` down to `folder` (each folder's own name and real path).
fn below(top: &str, folder: &str, out: &mut Vec<Value>) {
    let Some(rest) = folder.strip_prefix(top) else { return };
    let mut at = top.to_string();
    for name in rest.split('/').filter(|p| !p.is_empty()) {
        at = store::join(&at, name);
        out.push(crumb(name, Some(&at)));
    }
}

/// A person's display name, as Drive shows it ("Ann's files"); their username when unknown.
fn person(store: &Store, username: &str) -> String {
    crate::auth::users(store).into_iter().find(|u| u.username == username).map_or_else(|| username.to_string(), |u| u.name).trim().to_string()
}

/// The place of the file `id` at the real path `path`, for `a` who has `role` on it.
/// `{crumbs: [{label, folder}], text, can_move, why_not?, owner}`.
pub fn describe(store: &Store, a: &Access, path: &str, role: Role) -> Value {
    let folder = store::parent_of(path);
    let me = a.me().to_string();
    let mut crumbs = Vec::new();
    // Card 303 S2 (I11, 310 S1 L7): in a shared drive I'm in, the drive's own name, ahead of the
    // server owner's "<name>'s files" (a member never sees `+<id>`'s files).
    let drive = (a.in_drive(&folder) && a.folder_role(&folder) > Role::None)
        .then(|| store::space_of(&folder).to_string())
        .map(|top| (crate::drives::name_of(store, top.trim_start_matches('+')).unwrap_or_default(), top));
    if let Some((name, top)) = &drive {
        crumbs.push(crumb(name, Some(top)));
        below(top, &folder, &mut crumbs);
    } else if let Some(root) = a.given_root(&folder) {
        // A server folder given to me (card 116): Drive shows it by its own name.
        // Its name is the one Drive lists it by (the key in mounts::choices).
        let name = a
            .user
            .as_ref()
            .and_then(|u| crate::mounts::choices(store, u).into_iter().find(|(_, p)| *p == root).map(|(k, _)| k))
            .unwrap_or_else(|| store::base_of(&root));
        crumbs.push(crumb(&name, Some(&root)));
        below(&root, &folder, &mut crumbs);
    } else if a.user.is_none() {
        // Sign-in off: one space, no account folder at the top.
        crumbs.push(crumb("My files", Some("")));
        below("", &folder, &mut crumbs);
    } else if store::space_of(&folder) == me && !crate::mounts::private_path(&folder) {
        crumbs.push(crumb("My files", Some(&me)));
        below(&me, &folder, &mut crumbs);
    } else if a.admin_at(&folder) && !crate::mounts::private_path(&folder) {
        // The server's owner sees everyone's files (as Drive's Move places do).
        let top = store::space_of(&folder).to_string();
        crumbs.push(crumb(&format!("{}'s files", person(store, &top)), Some(&top)));
        below(&top, &folder, &mut crumbs);
    } else {
        // Shared with me: start at the shared folder; the owner's folders above it are never
        // named or sent (card 252). A file shared on its own has no folder to show.
        crumbs.push(crumb(SHARED, None));
        let (roots, _) = a.reachable_roots();
        if let Some(root) = roots.iter().filter(|r| crate::mounts::within(&folder, r)).min_by_key(|r| r.len()) {
            crumbs.push(crumb(&store::base_of(root), Some(root)));
            below(root, &folder, &mut crumbs);
        }
    }
    let text = crumbs.iter().filter_map(|c| c["label"].as_str()).collect::<Vec<_>>().join(" › ");
    let why_not = if role < Role::Edit { Some(VIEW_ONLY.to_string()) } else { store.being_moved(path).map(|_| MOVING.to_string()) };
    let mut reply = json!({
        "crumbs": crumbs,
        "text": text,
        "can_move": why_not.is_none(),
        "owner": drive.as_ref().map_or_else(|| store::space_of(path).to_string(), |(name, _)| name.clone()),
    });
    if let Some(why) = why_not {
        reply["why_not"] = json!(why);
    }
    reply
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;

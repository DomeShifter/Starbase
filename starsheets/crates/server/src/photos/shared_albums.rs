//! Shared albums (docs/photos-api.md, "Shared albums"): an album's owner lets named people in as
//! Viewer, Editor or Manager. The member list lives inside the album, in the owner's album file
//! (`"members": [["anna", "viewer"], …]`); the owner is always a Manager and is never on the list.
//!
//! The **album pass** opens a picture to a member ONLY through these album routes: the album
//! itself, `thumb/ID/SIZE?album=OWNER/ID`, `info/ID?album=` and `faces/ID?album=`. It is not part
//! of `sharing::Access::file_role`, so Drive listings, search, zip downloads, previews, comments
//! and the guest's own Timeline, Places, People and Events never see these pictures.
//!
//! A picture shows in a shared album while the album's owner, or the person who added it, may
//! still open it with their own account (so a picture moved to the Locked folder or the Bin
//! drops out for everyone at once). Everyone in the album sees it when one of those two may change
//! it; one they may only view shows to whoever may open it with their own account. Unknown album,
//! not a member, picture not in the album: all the same 404. Guests never get a picture's folder;
//! where it was taken and the names of the people in it are shown unless the owner turns them off
//! for that album (James 2026-11-29).
//!
//! - `GET albums/OWNER/ID`: `{"id", "owner", "name", "role", "members": [{"username", "name",
//!   "role"}], "show_places", "show_names", "photos", "waiting", "note"}`. For the album's owner a picture
//!   they have by the album only is marked `"album": "OWNER/ID"` and has an empty `folder`, and one they may open
//!   but not change says so with their own `"role"` in it. One of those outside the folders their Photos show, or whose
//!   place the album tells, says `"ask": "OWNER/ID"`: its preview and details are asked by the album.
//! - `POST albums/OWNER/ID/ACT`: `star` `{"files", "on"}` (anyone in it: my own star);
//!   `add` `{"files"}` (Editor: only pictures I may change myself, never locked ones; the answer says how many
//!   of the rest are `there` already, and in `left` why the others weren't added, or null, with the numbers in `left_by`; with `"undo"`: what I
//!   took out within the last day, as it was, [`put_back`]), `remove` `{"files"}` (Editor: the files stay); `rename` `{"name"}`, `delete`, `members`
//!   `{"people": {username: role | "remove"}, "link"}` (only who is named changes, accounts on this
//!   server only; `link`, the owner's, is saved with them or not at all; or the older whole list
//!   `{"members": [[username, role]]}`; `note`, for new people or a new link, and on the album
//!   page: how many of the pictures I put in it not everyone sees, or null) and
//!   `settings` `{"show_places", "show_names", "link"}` (Manager). `link` on: anyone signed in to
//!   this server who has the album's address opens it as a Viewer (Drive's "anyone with the link").

use std::collections::{HashMap, HashSet};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};

use super::albums::{self, Seen, files_of, ids_of};
use super::routes::{mark_stars, photo_json, stars_of};
use crate::store::failed_reads;
use crate::{App, Shared, auth, blocking, error, send_json, sharing};

const MAX_MEMBERS: usize = 200;
const MAX_FILES: usize = starbase_design::album_adding::MOST;

/// A member's role in an album: the same three words as Shared Drives (one enum, members.rs).
pub use crate::members::Role;

fn not_found() -> Response<Body> {
    error(404, "no such album")
}

fn user_named(a: &App, name: &str) -> Option<auth::User> {
    auth::users(&a.store).into_iter().find(|u| u.username == name)
}

fn members_of(al: &Value) -> Vec<(String, Role)> {
    al["members"].as_array().into_iter().flatten().filter_map(|m| Some((m[0].as_str()?.to_string(), Role::parse(m[1].as_str()?)?))).collect()
}

fn role_in(al: &Value, owner: &str, me: &str) -> Option<Role> {
    if me == owner {
        return Some(Role::Manager);
    }
    // "Anyone signed in with the link" (card 127 step 10, as Drive's link setting): a Viewer.
    members_of(al)
        .into_iter()
        .find(|(u, _)| u == me)
        .map(|(_, r)| r)
        .or_else(|| (!me.is_empty() && al["link"].as_bool() == Some(true)).then_some(Role::Viewer))
}

/// Card 355 S7: the album `key` ("owner/id") as `me` may open it through the member list: its
/// current name and my role. None when I am not a listed member (the owner and the link setting
/// give no notice), the album is gone, or its file can't be read (never a guess: the notice stays
/// hidden).
pub(crate) fn member_view(store: &crate::store::Store, me: &str, key: &str) -> Option<(String, Role)> {
    let (owner, id) = key.split_once('/').filter(|(o, i)| !o.is_empty() && !i.is_empty())?;
    if owner == me {
        return None;
    }
    let mut file = crate::spaces::try_json_strict(store, &albums::path_for(store, owner)).ok()?;
    let Some(Value::Array(all)) = file.remove("albums") else { return None };
    let al = all.iter().find(|al| al["id"] == id)?;
    let role = members_of(al).into_iter().find(|(u, _)| u == me).map(|(_, r)| r)?;
    Some((al["name"].as_str()?.to_string(), role))
}

/// Whether guests see where the album's pictures were taken (`show_places`) or the names of the
/// people in them (`show_names`): shown unless the owner turned it off.
pub(super) fn shows(al: &Value, key: &str) -> bool {
    al[key].as_bool().unwrap_or(true)
}

/// `owner`'s albums, where album `id` is in them, and my role in it; the same 404 otherwise.
fn find(a: &App, me: &Option<auth::User>, owner: &str, id: &str) -> Result<(Vec<Value>, usize, Role), Response<Body>> {
    let me = me.as_ref().ok_or_else(not_found)?;
    if !a.auth || user_named(a, owner).is_none() {
        return Err(not_found());
    }
    let all = albums::load_for(a, owner);
    let at = all.iter().position(|al| al["id"] == id).ok_or_else(not_found)?;
    let role = role_in(&all[at], owner, &me.username).ok_or_else(not_found)?;
    Ok((all, at, role))
}

fn opens(acc: &sharing::Access, file: &str) -> bool {
    acc.file_paths.contains_key(file) && acc.file_role(file) >= sharing::Role::View
}

/// Which pictures of an album show to `viewer`. One `Access` per person, built when first needed.
pub(super) struct Sight<'a> {
    a: &'a App,
    owner: String,
    /// Who is looking (review 7, M1): an album row for a drive picture (saved before drive pictures
    /// were refused) shows only to the drive's members.
    viewer: Option<auth::User>,
    /// What the viewer may do with their own account.
    own: Option<std::sync::Arc<sharing::Access>>,
    accs: HashMap<String, Option<sharing::Access>>,
    /// The folders asked about, for this request.
    dirs: crate::store::FolderLooks,
}

impl<'a> Sight<'a> {
    pub(super) fn new(a: &'a App, owner: &str, viewer: Option<&auth::User>) -> Sight<'a> {
        Sight { a, owner: owner.to_string(), viewer: viewer.cloned(), own: None, accs: HashMap::new(), dirs: Default::default() }
    }

    /// The picture's path while the album's owner, or whoever added it, may still open it, and whether
    /// one of them may pass it on to everyone in the album.
    fn kept(&mut self, al: &Value, file: &str) -> Option<(String, bool)> {
        let mut path = None;
        for who in std::iter::once(self.owner.as_str()).chain(al["added"][file].as_str()) {
            let a = self.a;
            // A removed account sees nothing (never the "no sign-in" everything). `new`, not `cached`: these are
            // other people's rights, on which this picture is passed on, and `cached` may answer by a settings
            // file that was changed outside the program up to a second ago.
            if !self.accs.contains_key(who) {
                self.accs.insert(who.to_string(), user_named(a, who).map(|u| sharing::Access::new(&a.store, a.auth, Some(&u))));
            }
            let Some(Some(acc)) = self.accs.get(who) else { continue };
            if let Some(p) = albums::openable_in(&a.store, acc, file, &mut self.dirs) {
                if acc.may_pass_on(file) {
                    return Some((p, true));
                }
                path = Some(p);
            }
        }
        path.map(|p| (p, false))
    }

    /// The picture as the viewer sees it in album `al`, if it shows to them. Whether they may know
    /// where it was taken: the album's switch, or what they may know anyway for the album's owner
    /// and for a picture they see by their own account.
    pub(super) fn of(&mut self, al: &Value, file: &str) -> Option<Seen> {
        self.look(al, file).map(|(s, _)| s)
    }

    /// The picture's path if it shows to the viewer in album `al`, and whether it is passed on to everyone in it.
    pub(super) fn shown(&mut self, al: &Value, file: &str) -> Option<(String, bool)> {
        let (path, passed_on) = self.kept(al, file)?;
        let (a, viewer) = (self.a, self.viewer.as_ref()?);
        if sharing::may_be_in_a_drive(&a.store, &path) && sharing::Access::path_for(&a.store, a.auth, Some(viewer), file).is_none() {
            return None;
        }
        if !passed_on && !opens(self.own.get_or_insert_with(|| sharing::Access::cached(&a.store, a.auth, Some(viewer), false)), file) {
            return None;
        }
        Some((path, passed_on))
    }

    /// [`Sight::of`], and whether the picture is passed on to everyone in the album.
    fn look(&mut self, al: &Value, file: &str) -> Option<(Seen, bool)> {
        let (path, passed_on) = self.shown(al, file)?;
        let (a, viewer) = (self.a, self.viewer.as_ref()?);
        let by_album = passed_on && shows(al, "show_places");
        let place = if passed_on && viewer.username != self.owner {
            by_album
        } else {
            by_album || albums::may_know_place(self.own.get_or_insert_with(|| sharing::Access::cached(&a.store, a.auth, Some(viewer), false)), file)
        };
        Some(((file.to_string(), path, place), passed_on))
    }

    /// Whether the viewer has `file` by the album only: it isn't theirs to open with their own account
    /// ([`details`] and the thumbnails answer by the album then).
    pub(super) fn by_album_only(&mut self, file: &str) -> bool {
        self.own_role(file) == sharing::Role::None
    }

    /// Whether the viewer may open `file` at `path` themselves, but outside the folders they chose for their own
    /// Photos: the thumbnail's own route shows those only by the album.
    pub(super) fn outside_my_photos(&mut self, file: &str, path: &str) -> bool {
        self.own_role(file) != sharing::Role::None && self.own.as_ref().is_some_and(|own| !own.photo_allowed(&self.a.store, path))
    }

    /// What the viewer may do with `file` by their own account.
    fn own_role(&mut self, file: &str) -> sharing::Role {
        let (a, viewer) = (self.a, self.viewer.as_ref());
        let own = self.own.get_or_insert_with(|| sharing::Access::cached(&a.store, a.auth, viewer, false));
        if opens(own, file) { own.file_role(file) } else { sharing::Role::None }
    }
}

/// Whether anyone but its owner may open album `al`: by name, or with its link.
pub(super) fn is_shared(al: &Value) -> bool {
    !members_of(al).is_empty() || al["link"].as_bool() == Some(true)
}

/// Who put `file` in album `al` of `owner`.
fn put_in_by<'v>(al: &'v Value, owner: &'v str, file: &str) -> &'v str {
    al["added"][file].as_str().unwrap_or(owner)
}

/// What to tell someone about the `n` pictures they put in a shared album that show only to people who may
/// open them anyway. Nobody is told about anybody else's pictures. `added`: they surely put them in themselves;
/// the owner's own album also holds, as the owner's, what somebody put in whose account is gone.
pub(super) fn view_only_words(n: usize, added: bool) -> Option<String> {
    let you = if added { " you added" } else { "" };
    match n {
        0 => None,
        1 => Some(format!("In this album, 1 picture{you} shows only to people who can already open it: it isn't shared with you as \"Can edit\".")),
        n => Some(format!(
            "In this album, {n} pictures{you} show only to people who can already open them: they aren't shared with you as \"Can edit\"."
        )),
    }
}

/// How many pictures of album `al` of `owner` show to `me`, and how many of those I put in myself without
/// being able to pass them on (for [`view_only_words`]).
fn counts(a: &App, owner: &str, me: &auth::User, al: &Value) -> (usize, usize) {
    let mut sight = Sight::new(a, owner, Some(me));
    let (mut shown, mut view_only) = (0, 0);
    for f in files_of(al) {
        let Some((_, passed_on)) = sight.shown(al, &f) else { continue };
        shown += 1;
        view_only += usize::from(!passed_on && put_in_by(al, owner, &f) == me.username);
    }
    (shown, view_only)
}

/// The album pass: the picture's path and the album, when `file` is in album `OWNER/ID`, I am a
/// member and the picture still shows in it. `None` for everything else.
pub(super) fn pass(a: &App, me: &Option<auth::User>, album: &str, file: &str) -> Option<(String, Value)> {
    seen_in(a, me, album, file).map(|(s, al)| (s.1, al))
}

/// Whether album `album` tells me where `file` was taken, as its page does ([`Sight::of`]).
pub(super) fn tells_place(a: &App, me: &Option<auth::User>, album: &str, file: &str) -> bool {
    seen_in(a, me, album, file).is_some_and(|(s, _)| s.2)
}

fn seen_in(a: &App, me: &Option<auth::User>, album: &str, file: &str) -> Option<(Seen, Value)> {
    let (owner, id) = album.split_once('/')?;
    let (mut all, at, _) = find(a, me, owner, id).ok()?;
    let al = all.swap_remove(at);
    if !files_of(&al).iter().any(|f| f == file) {
        return None;
    }
    Sight::new(a, owner, me.as_ref()).of(&al, file).map(|s| (s, al))
}

/// An album shared with me: its card and the pictures in it.
pub(super) type SharedAlbum = (Value, Vec<Seen>);

/// The albums other people shared with me by name: a card (no count or cover yet) and the pictures in it,
/// each with whether I may know where it was taken (as in [`open`]).
pub(super) fn shared_with_me(a: &App, me: &Option<auth::User>) -> Vec<SharedAlbum> {
    let Some(me) = me.as_ref().filter(|_| a.auth) else { return Vec::new() };
    shared_by(a, me, auth::users(&a.store), false).0
}

/// [`shared_with_me`] for an answer that must not be short without saying so (card 586): the owners whose
/// albums can't be read just now are left out whole, and the second value says that there were any. The
/// error when nothing can be told at all.
pub(super) fn try_shared_with_me(a: &App, me: &auth::User) -> Result<(Vec<SharedAlbum>, bool), super::library::Unreadable> {
    let failed = failed_reads::count_here();
    let users = auth::users(&a.store);
    if failed_reads::count_here() != failed {
        return Err(super::library::Unreadable);
    }
    Ok(shared_by(a, me, users, true))
}

/// The albums `users` shared with me. `strict`: an owner is left out whole when a read failed while
/// their pictures were worked out, and the second value says so.
fn shared_by(a: &App, me: &auth::User, users: Vec<auth::User>, strict: bool) -> (Vec<SharedAlbum>, bool) {
    let (mut out, mut lost) = (Vec::new(), false);
    for u in users.into_iter().filter(|u| u.username != me.username) {
        let mut sight = Sight::new(a, &u.username, Some(me));
        let (before, failed) = (out.len(), failed_reads::count_here());
        let theirs = if strict { albums::try_load_for(a, &u.username).ok() } else { Some(albums::load_for(a, &u.username)) };
        lost |= theirs.is_none();
        for al in theirs.into_iter().flatten() {
            // Only what names me. An album with "anyone with the link" on opens at its address ([`find`]).
            let Some(role) = members_of(&al).into_iter().find(|(m, _)| *m == me.username).map(|(_, r)| r) else { continue };
            let vis = files_of(&al).iter().filter_map(|f| sight.of(&al, f)).collect();
            let card = json!({"id": al["id"], "name": al["name"], "owner": u.username, "owner_name": u.name, "role": role.name(),
                // The other people in it, seen from me: the owner plus every member but me (card 111).
                "people": members_of(&al).len()});
            out.push((card, vis));
        }
        if strict && failed_reads::count_here() != failed {
            out.truncate(before);
            lost = true;
        }
    }
    (out, lost)
}

/// The people in album `al` of `owner`, the owner (a Manager) first, as `[{"username", "name", "role"}]`.
pub(super) fn people(a: &App, owner: &str, al: &Value) -> Value {
    let users: HashMap<String, String> = auth::users(&a.store).into_iter().map(|u| (u.username, u.name)).collect();
    let person = |u: &str, r: Role| json!({"username": u, "name": users.get(u).cloned().unwrap_or_default(), "role": r.name()});
    json!(std::iter::once(person(owner, Role::Manager)).chain(members_of(al).iter().map(|(u, r)| person(u, *r))).collect::<Vec<_>>())
}

/// An album opened: itself, my role, its people, the pictures I see, which of them my note is about, and
/// what its owner may do with each one that isn't theirs to change: [`sharing::Role::None`] for one they have by
/// the album only (a member asks by the album for all of them). Last the ones outside the folders their Photos show.
type Opened = (Value, Role, Value, Vec<Seen>, HashSet<String>, HashMap<String, sharing::Role>, HashSet<String>);

pub(super) async fn open(app: &Shared, me: Option<auth::User>, owner: String, id: String) -> Response<Body> {
    let stars = stars_of(app, me.as_ref()).await;
    let mine = me.as_ref().is_some_and(|u| u.username == owner);
    let key = format!("{owner}/{id}");
    let got = blocking(app, move |a| -> Result<Opened, Response<Body>> {
        let (mut all, at, role) = find(a, &me, &owner, &id)?;
        let al = all.swap_remove(at);
        let mut sight = Sight::new(a, &owner, me.as_ref());
        let who = me.as_ref().map_or("", |u| u.username.as_str());
        let (mut vis, mut view_only, mut less, mut outside) = (Vec::new(), HashSet::new(), HashMap::new(), HashSet::new());
        for f in files_of(&al) {
            let Some((s, passed_on)) = sight.look(&al, &f) else { continue };
            if mine && sight.outside_my_photos(&f, &s.1) {
                outside.insert(f.clone());
            }
            vis.push(s);
            if let Some(r) = mine.then(|| sight.own_role(&f)).filter(|r| *r < sharing::Role::Edit) {
                less.insert(f.clone(), r);
            }
            if !passed_on && is_shared(&al) && put_in_by(&al, &owner, &f) == who {
                view_only.insert(f);
            }
        }
        let members = people(a, &owner, &al);
        Ok((al, role, members, vis, view_only, less, outside))
    })
    .await;
    let (al, role, members, vis, view_only, less, outside) = match got {
        Some(Ok(g)) => g,
        Some(Err(e)) => return e,
        None => return error(500, "server error"),
    };
    let app = app.clone();
    // Card 364 slice 4c-1: a failed index read is 503, never an empty shared album.
    let (rows, waiting) = match albums::rows_reply(crate::lockstat::spawn_blocking(move || albums::rows_of_album(&app, vis)).await) {
        Ok(got) => got,
        Err(e) => return e,
    };
    let mut photos: Vec<Value> = rows
        .iter()
        .map(|(id, r, g)| {
            let mut p = photo_json(r, id, *g);
            let less = less.get(id).copied();
            let only_here = less == Some(sharing::Role::None);
            if only_here {
                p["album"] = json!(key);
            } else if let Some(r) = less {
                p["role"] = json!(r.name());
            }
            // Info of one I may only look at says the place when the album does: asked by the album.
            if outside.contains(id) || (less.is_some() && !only_here && *g) {
                p["ask"] = json!(key);
            }
            if !mine || only_here {
                // The owner's folders mean nothing to guests and would show how their files are laid out.
                p["folder"] = json!("");
            }
            p
        })
        .collect();
    mark_stars(&mut photos, &stars);
    let note = view_only_words(rows.iter().filter(|r| view_only.contains(&r.0)).count(), !mine);
    send_json(
        &json!({
            "id": al["id"], "owner": members[0]["username"], "name": al["name"], "role": role.name(), "members": members, "link": al["link"].as_bool() == Some(true),
            "show_places": shows(&al, "show_places"), "show_names": shows(&al, "show_names"), "photos": photos, "waiting": waiting, "note": note,
        }),
        200,
    )
}

fn set_added(al: &mut Value, file: &str, who: Option<&str>) {
    if !al["added"].is_object() {
        al["added"] = json!({});
    }
    if let Some(m) = al["added"].as_object_mut() {
        match who {
            Some(w) => m.insert(file.to_string(), json!(w)),
            None => m.remove(file),
        };
    }
}

/// How long a removal can be undone, in seconds.
const UNDO_FOR: u64 = 24 * 3600;

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Takes the pictures `ids` out of album `al` for `by`; the ones that were in it. For Undo the album keeps,
/// for a day, who took each one out and who had put it in: `"removed": {file: [by, adder or null, when]}`.
pub(super) fn take_out(al: &mut Value, ids: &[String], by: &str) -> Vec<String> {
    let asked: HashSet<&String> = ids.iter().collect();
    let (gone, stay): (Vec<String>, Vec<String>) = files_of(al).into_iter().partition(|f| asked.contains(f));
    al["files"] = json!(stay);
    let now = now();
    let mut kept = al["removed"].as_object().cloned().unwrap_or_default();
    kept.retain(|_, r| r[2].as_u64().is_some_and(|at| now.saturating_sub(at) < UNDO_FOR));
    for f in &gone {
        kept.insert(f.clone(), json!([by, al["added"][f], now]));
        set_added(al, f, None);
    }
    al["removed"] = Value::Object(kept);
    gone
}

/// Undo of [`take_out`]: the pictures `ids` that `by` took out, back in album `al` as put in by whoever had put
/// them in. Only by the album's own list, never by the request, and all of them or none. Who sees them is
/// judged anew each time, as for every picture in an album.
pub(super) fn put_back(al: &mut Value, ids: &[String], by: &str) -> Result<Vec<String>, Response<Body>> {
    let mut files = files_of(al);
    let mut have: HashSet<String> = files.iter().cloned().collect();
    let missing: Vec<&String> = ids.iter().filter(|f| have.insert((*f).clone())).collect();
    let now = now();
    let mine = |f: &String| {
        let r = &al["removed"][f];
        r[0] == by && r[2].as_u64().is_some_and(|at| now.saturating_sub(at) < UNDO_FOR)
    };
    if files.len() + missing.len() > MAX_FILES || !missing.iter().all(|f| mine(f)) {
        return Err(error(409, "That can't be undone any more: the album has changed since."));
    }
    let mut back = Vec::new();
    for f in missing {
        let adder = al["removed"][f][1].as_str().map(str::to_string);
        set_added(al, f, adder.as_deref());
        files.push(f.clone());
        back.push(f.clone());
    }
    al["files"] = json!(files);
    forget_removed(al, &back);
    Ok(back)
}

/// The pictures `ids` are in album `al` again: an earlier removal can't be undone any more.
pub(super) fn forget_removed(al: &mut Value, ids: &[String]) {
    if let Some(m) = al.get_mut("removed").and_then(Value::as_object_mut) {
        ids.iter().for_each(|f| drop(m.remove(f)));
    }
}

/// The member list after a sharing request from someone with album role `you` (`mine`: they
/// own it). Either a per-person diff `{"people": {username: "viewer" | "editor" | "manager" |
/// "remove"}}` (card 159: only the people named change) or the whole list `{"members":
/// [[username, role]]}` (the apps' old request: everyone left out is removed). Same rules as
/// files (`starbase_design::share_rule`): "Can add photos" (editor) and up may share, up to
/// their own role, never the owner, never someone above them. A deleted account never blocks a
/// save: it is left as it was and named in the second list.
fn new_members(a: &App, owner: &str, you: Role, mine: bool, al: &Value, b: &Value) -> Result<(Vec<Value>, Vec<String>), Response<Body>> {
    use starbase_design::share_rule;
    let users: HashSet<String> = auth::users(&a.store).into_iter().map(|u| u.username).collect();
    let bad_role = || error(400, "Each member is a username and a role: viewer, editor or manager.");
    let mut out = members_of(al);
    let mut want: Vec<(String, Option<Role>)> = Vec::new();
    if let Some(people) = b["people"].as_object() {
        for (u, r) in people {
            let r = r.as_str().unwrap_or("");
            want.push((u.clone(), if r == "remove" { None } else { Some(Role::parse(r).ok_or_else(bad_role)?) }));
        }
    } else {
        let mut sent = Vec::new();
        for m in b["members"].as_array().ok_or_else(|| error(400, "Send the members as a list."))? {
            let (Some(u), Some(r)) = (m[0].as_str(), m[1].as_str().and_then(Role::parse)) else { return Err(bad_role()) };
            sent.push((u.to_string(), Some(r)));
        }
        want.extend(out.iter().filter(|(u, _)| !sent.iter().any(|(x, _)| x == u)).map(|(u, _)| (u.clone(), None)));
        want.extend(sent);
    }
    let mut skipped = Vec::new();
    for (u, to) in want {
        if u == owner {
            return Err(error(if mine { 400 } else { 403 }, "The album's owner is always a Manager and can't be changed or removed."));
        }
        let from = out.iter().find(|(x, _)| *x == u).map(|(_, r)| *r);
        if to.is_some() && !users.contains(&u) {
            if from.is_some() {
                skipped.push(u);
                continue;
            }
            return Err(error(400, &format!("There's no account called {u} on this server.")));
        }
        // Taking a deleted account off needs no rank: it can't come back, and the whole-list request
        // removes everyone left out (an Editor's old-style save must not 403 on a ghost Manager).
        let ghost_out = to.is_none() && !users.contains(&u);
        if !ghost_out {
            share_rule::may_set_person(you.shared(), from.map(Role::shared), to.map(Role::shared)).map_err(|e| error(403, e))?;
        }
        match (from, to) {
            (Some(x), Some(y)) if x == y => {}
            (Some(_), Some(r)) => out.iter_mut().filter(|(x, _)| *x == u).for_each(|m| m.1 = r),
            (None, Some(r)) => out.push((u, r)),
            (_, None) => out.retain(|(x, _)| *x != u),
        }
    }
    if out.len() > MAX_MEMBERS {
        return Err(error(400, "That's too many people for one album."));
    }
    Ok((out.into_iter().map(|(u, r)| json!([u, r.name()])).collect(), skipped))
}

pub(super) async fn change(app: &Shared, me: Option<auth::User>, owner: String, id: String, act: String, b: Value) -> Response<Body> {
    let r = blocking(app, move |a| -> Result<Value, Response<Body>> {
        let (mut all, at, role) = find(a, &me, &owner, &id)?;
        let Some(me) = me else { return Err(not_found()) };
        let need = match act.as_str() {
            "star" => Role::Viewer,
            // Sharing: "Can add photos" and up, up to their own role (card 159, new_members).
            "add" | "remove" | "members" => Role::Editor,
            "rename" | "delete" | "settings" => Role::Manager,
            _ => return Err(error(404, "not found")),
        };
        if role < need {
            return Err(error(
                403,
                if act == "members" {
                    starbase_design::share_rule::NOT_YOURS
                } else if need == Role::Editor {
                    "Viewers can't change this album."
                } else {
                    "Only the album's Managers can do that."
                },
            ));
        }
        // The delete and the places/names switches are the owner's own, like Google Photos.
        if matches!(act.as_str(), "delete" | "settings") && me.username != owner {
            return Err(error(403, "Only the album's owner can do that."));
        }
        let ids = ids_of(&b)?;
        let mut changed: Vec<String> = Vec::new();
        let mut skipped: Vec<String> = Vec::new();
        let mut told: Vec<(String, Role)> = Vec::new();
        let mut note: Option<String> = None;
        let mut rest = albums::Rest::default();
        let (had, had_link) = (members_of(&all[at]), all[at]["link"].as_bool() == Some(true));
        match act.as_str() {
            "star" => {
                // My own star, on pictures in this album that still show in it.
                let on = b["on"].as_bool().unwrap_or(true);
                let have: HashSet<String> = files_of(&all[at]).into_iter().collect();
                let mut sight = Sight::new(a, &owner, Some(&me));
                for f in ids.iter().filter(|f| have.contains(*f)) {
                    if sight.of(&all[at], f).is_some() {
                        crate::spaces::set_star(&a.store, &me, &format!("f:{f}"), on).map_err(|_| error(500, "couldn't save the star"))?;
                        changed.push(f.clone());
                    }
                }
                return Ok(json!({"on": on, "ids": changed}));
            }
            "add" if b["undo"].as_bool() == Some(true) => changed = put_back(&mut all[at], &ids, &me.username)?,
            "add" => {
                // Only my own pictures or ones I may edit (not view-only ones from a third person, never
                // through any album, never locked ones).
                let acc = sharing::Access::new(&a.store, a.auth, Some(&me));
                let mut files = files_of(&all[at]);
                // One that is there already but not for everyone goes on through me, when I may pass it on.
                let have: HashSet<String> = files.iter().cloned().collect();
                let mut sight = Sight::new(a, &owner, Some(&me));
                let asked: HashSet<&String> = ids.iter().filter(|f| have.contains(*f)).collect();
                let mut taken_over = 0;
                for f in asked.into_iter().filter(|f| me.username != owner && acc.may_pass_on(f) && albums::why_not(a, &acc, f, true).is_none()) {
                    if !sight.kept(&all[at], f).is_some_and(|(_, passed_on)| passed_on) {
                        set_added(&mut all[at], f, Some(&me.username));
                        taken_over += 1;
                    }
                }
                let taken_over = match taken_over {
                    0 => None,
                    1 => Some("1 picture that was already in this album now shows to everyone in it.".to_string()),
                    n => Some(format!("{n} pictures that were already in this album now show to everyone in it.")),
                };
                changed = albums::add_new(&mut files, ids.iter().map(String::as_str), MAX_FILES, |f| albums::why_not(a, &acc, f, true).is_none());
                for f in changed.iter().filter(|_| me.username != owner) {
                    set_added(&mut all[at], f, Some(&me.username));
                }
                all[at]["files"] = json!(files);
                forget_removed(&mut all[at], &changed);
                let al = &all[at];
                rest = albums::rest_of(&ids, &changed, &files, |f| sight.of(al, f).is_some(), |f| albums::why_not(a, &acc, f, true));
                let limited = |f: &&String| is_shared(al) && !sight.kept(al, f).is_some_and(|(_, passed_on)| passed_on);
                let view_only = view_only_words(changed.iter().filter(limited).count(), true);
                let words: Vec<String> = taken_over.into_iter().chain(view_only).collect();
                note = (!words.is_empty()).then(|| words.join(" "));
            }
            "remove" => changed = take_out(&mut all[at], &ids, &me.username),
            "rename" => {
                let n = b["name"].as_str().unwrap_or("").trim().to_string();
                if n.is_empty() || n.chars().count() > 80 || n.chars().any(char::is_control) {
                    return Err(error(400, "An album's name is 1 to 80 characters."));
                }
                all[at]["name"] = json!(n);
            }
            "members" => {
                let before = members_of(&all[at]);
                let (list, gone) = new_members(a, &owner, role, me.username == owner, &all[at], &b)?;
                all[at]["members"] = json!(list);
                skipped = gone;
                // Card 550: the Share window's link goes with its people: one save, or none.
                if let Some(on) = b["link"].as_bool() {
                    set_link(&mut all[at], role, me.username == owner, on)?;
                }
                // Card 355 S7: only people who were NOT members and now are get a notice (never the
                // owner or the saver: both are always in the list already); a role change, a removal
                // and an Undo (quiet) tell nobody.
                if b["quiet"].as_bool() != Some(true) {
                    told = members_of(&all[at])
                        .into_iter()
                        .filter(|(u, _)| !before.iter().any(|(x, _)| x == u))
                        .collect();
                }
            }
            "settings" => {
                if let Some(on) = b["link"].as_bool() {
                    set_link(&mut all[at], role, me.username == owner, on)?;
                }
                for k in ["show_places", "show_names"] {
                    if let Some(on) = b[k].as_bool() {
                        all[at][k] = json!(on);
                    }
                }
            }
            _ => {
                // delete: the album goes for everyone; the pictures stay where they are.
                all.remove(at);
                albums::save_for(a, &owner, all)?;
                return Ok(json!({"deleted": true}));
            }
        }
        let al = &all[at];
        // Somebody new may open the album now. Not for a removal or another role.
        let link_on = !had_link && al["link"].as_bool() == Some(true);
        let (shown, view_only) = counts(a, &owner, &me, al);
        if link_on || members_of(al).iter().any(|(u, _)| !had.iter().any(|(x, _)| x == u)) {
            note = view_only_words(view_only, me.username != owner);
        }
        let out = json!({"id": al["id"], "name": al["name"], "count": shown, "added": if act == "add" { changed.len() } else { 0 },
            "there": rest.there, "left": rest.words(), "left_by": rest.left, "ids": changed,
            "members": al["members"], "show_places": shows(al, "show_places"), "show_names": shows(al, "show_names"), "link": al["link"].as_bool() == Some(true), "skipped": skipped, "note": note});
        albums::save_for(a, &owner, all)?;
        // After the save succeeded; a notice that can't be written is logged, never fails the share.
        for (person, r) in told {
            if let Err(e) = crate::sharenotices::told(&a.store, &person, "album", &format!("{owner}/{id}"), &me.username, r.name()) {
                eprintln!("share notice: couldn't tell {person} about an album: {e}");
            }
        }
        Ok(out)
    })
    .await;
    match r {
        Some(Ok(v)) => send_json(&v, 200),
        Some(Err(e)) => e,
        None => error(500, "server error"),
    }
}

/// `GET info/ID?album=` or `faces/ID?album=` through the album pass. `None` when I may see the
/// picture through my own account (the usual route answers then, unchanged).
pub(super) async fn details(app: &Shared, me: Option<auth::User>, album: String, id: String, faces: bool) -> Option<Response<Body>> {
    let r = blocking(app, move |a| -> Option<Result<Value, Response<Body>>> {
        if sharing::file_role(&a.store, a.auth, me.as_ref(), &id) >= sharing::Role::View {
            return None;
        }
        let Some((path, al)) = pass(a, &me, &album, &id) else { return Some(Err(not_found())) };
        if faces {
            // The owner's names (names only: no links into the owner's People pages).
            let owner = album.split_once('/').map(|(o, _)| o).unwrap_or_default();
            let names = shows(&al, "show_names");
            let got = if names { user_named(a, owner).and_then(|u| super::people::looked_at(a, Some(u), &id).ok().flatten()) } else { None };
            // `null`: the album shows names, and the owner's People doesn't have this picture.
            let names = if names && got.is_none() { Value::Null } else { json!(names) };
            let people: Vec<Value> = got
                .as_ref()
                .and_then(|g| g["people"].as_array())
                .into_iter()
                .flatten()
                .map(|p| json!({"name": p["name"], "box": p["box"]}))
                .collect();
            return Some(Ok(json!({"on": super::service(&a.store).is_some_and(|s| s.faces_on()), "names": names, "people": people, "unnamed": 0})));
        }
        let file = a.store.safe_file(&path).and_then(|p| std::fs::File::open(p).ok());
        let mut d = super::info::details_of(file.as_ref());
        if !shows(&al, "show_places") {
            (d.lat, d.lon, d.alt) = (None, None, None);
        }
        Some(Ok(json!({"exif": d, "info": {}, "keywords": [], "folder": "", "etag": null, "writable": false,
            "reason": "This picture is shared with you in an album.", "album": true})))
    })
    .await;
    match r {
        Some(None) => None,
        Some(Some(Ok(v))) => Some(send_json(&v, 200)),
        Some(Some(Err(e))) => Some(e),
        None => Some(error(500, "server error")),
    }
}

/// The file holding `username`'s own albums.
pub fn own_file(store: &crate::store::Store, username: &str) -> std::path::PathBuf {
    albums::path_for(store, username)
}

/// Album files as they are to be saved: (file, its whole content).
pub type Lists = Vec<(std::path::PathBuf, serde_json::Map<String, Value>)>;

/// Every album of `people` put through `change` (true = it changed): the files that differ, not
/// saved yet. A file that can't be read is an error, never "no albums" (card 512).
pub(super) fn edited(store: &crate::store::Store, people: &[String], change: impl Fn(&mut Value) -> bool) -> std::io::Result<Lists> {
    let mut out = Vec::new();
    for who in people {
        let path = albums::path_for(store, who);
        let unread =
            |e: std::io::Error| std::io::Error::new(e.kind(), format!("{who}'s albums can't be read: {}.", e.to_string().trim_end_matches('.')));
        let mut all = crate::spaces::try_json_strict(store, &path).map_err(unread)?;
        let Some(Value::Array(list)) = all.get_mut("albums") else { continue };
        let mut changed = false;
        for al in list.iter_mut() {
            changed |= change(al);
        }
        if changed {
            out.push((path, all));
        }
    }
    Ok(out)
}

pub(super) fn drop_member(al: &mut Value, username: &str) -> bool {
    let Some(Value::Array(m)) = al.get_mut("members") else { return false };
    let before = m.len();
    m.retain(|x| x[0].as_str() != Some(username));
    m.len() != before
}

/// `username` no longer stands as the one who added a picture, nor in the list of what was taken out.
pub(super) fn drop_adder(al: &mut Value, username: &str) -> bool {
    let mut changed = false;
    if let Some(Value::Object(m)) = al.get_mut("added") {
        let before = m.len();
        m.retain(|_, w| w.as_str() != Some(username));
        changed = m.len() != before;
    }
    if let Some(Value::Object(m)) = al.get_mut("removed") {
        let before = m.len();
        m.retain(|_, r| r[0].as_str() != Some(username));
        changed |= m.len() != before;
        for r in m.values_mut().filter(|r| r[1].as_str() == Some(username)) {
            r[1] = Value::Null;
            changed = true;
        }
    }
    changed
}

/// `people`'s album files without `username` on any member list, for [`save_lists`]. Before an
/// account is removed (card 512): who added a picture stays until the account is really gone.
pub fn lists_without(store: &crate::store::Store, people: &[String], username: &str) -> std::io::Result<Lists> {
    edited(store, people, |al| drop_member(al, username))
}

/// The people among `people` who have an album that names `username`.
pub fn owners_naming(store: &crate::store::Store, people: &[String], username: &str) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    for who in people {
        if !edited(store, std::slice::from_ref(who), |al| drop_member(al, username) | drop_adder(al, username))?.is_empty() {
            out.push(who.clone());
        }
    }
    Ok(out)
}

/// Saves every one of `lists`; one that fails doesn't stop the others, the first error is returned.
pub fn save_lists(store: &crate::store::Store, lists: Lists) -> std::io::Result<()> {
    let mut out = Ok(());
    for (path, all) in lists {
        out = out.and(store.save_json(&path, &Value::Object(all)));
    }
    out
}

/// Turns the album's link on or off: its owner's own switch. The value it already has changes
/// nothing and is never refused.
fn set_link(al: &mut Value, you: Role, mine: bool, on: bool) -> Result<(), Response<Body>> {
    let was = al["link"].as_bool() == Some(true);
    if was == on {
        return Ok(());
    }
    if !mine {
        return Err(error(403, "Only the album's owner can change its link."));
    }
    // "Anyone signed in with the link" is General access (Viewer): the shared rule decides.
    let role = |on: bool| on.then_some(starbase_design::Role::Viewer);
    starbase_design::share_rule::may_set_general(you.shared(), role(was), role(on)).map_err(|e| error(403, e))?;
    al["link"] = json!(on);
    Ok(())
}

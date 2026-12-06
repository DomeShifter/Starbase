//! An album's Share window (shared albums, card #69): the ONE Share window of every app
//! (`starbase_design::ui::share_dialog`, card 159 step D) with [`Kind::Album`]: the roles Viewer,
//! Editor and Manager, no General access or public link, and only Managers may change who is in
//! it (`share_rule::may_set_album_member`, which the server enforces too). Only named people with
//! an account on this server. The server side is `crates/server/src/photos/shared_albums.rs`
//! (`POST albums/OWNER/ID/members` with `{"people": {username: role | "remove"}}`: only the
//! people changed). Photos is always dark, so the window is too.

use serde_json::{Map, Value as Json, json};
use starbase_design::Role;
use starbase_design::ui::Look;
use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareEvent, ShareOut, SharePerson};

use super::Got;
use super::albums::{Card, Inbox, album_path, get, post_get};
use crate::house;
use crate::store::Backend;

#[derive(Default)]
pub(in crate::home) struct AlbumShare {
    dialog: Option<ShareDialog>,
    /// The album as OWNER/ID.
    key: String,
    /// The two answers the window waits for: the album (members + my role) and the accounts.
    album: Option<Json>,
    users: Option<Json>,
    out: ShareOut,
    /// The pass it was last drawn in (the library and the album tab both draw it; once a pass).
    drawn: u64,
}

/// My username (the owner of my own albums).
#[cfg(target_arch = "wasm32")]
pub(super) fn my_username() -> String {
    crate::account::me().map(|m| m.username).unwrap_or_default()
}
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn my_username() -> String {
    String::new()
}

/// The album's answer and the accounts as the window's people: (with access, owner first;
/// everyone; the owner; my role). An album Manager is [`Role::Owner`] in the shared rules.
fn people(album: &Json, users: &Json, me: &str) -> (Vec<SharePerson>, Vec<SharePerson>, String, Role) {
    let person = |p: &Json, role: Option<Role>| SharePerson {
        username: p["username"].as_str().unwrap_or("").into(),
        name: p["name"].as_str().unwrap_or("").into(),
        colour: p["colour"].as_str().unwrap_or("").into(),
        role,
        you: !me.is_empty() && p["username"].as_str() == Some(me),
    };
    let with: Vec<SharePerson> = album["members"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| person(m, Some(Role::or_viewer(m["role"].as_str()))))
        .collect();
    let owner = with.first().map(|p| p.username.clone()).unwrap_or_default();
    let everyone = users.as_array().into_iter().flatten().map(|u| person(u, None)).collect();
    (with, everyone, owner, Role::or_viewer(album["role"].as_str()))
}

/// The request body for Done: only the people changed.
fn body(people: &[(String, &'static str)]) -> Json {
    let map: Map<String, Json> = people.iter().map(|(u, w)| (u.clone(), json!(w))).collect();
    json!({ "people": map })
}

impl AlbumShare {
    /// Opens the window for album `c` and asks for its members and the accounts on this server.
    pub fn open(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox, c: &Card) {
        let owner = if c.owner.is_empty() { my_username() } else { c.owner.clone() };
        let key = format!("{owner}/{}", c.id);
        *self = AlbumShare { dialog: Some(ShareDialog::new(Kind::Album, &c.name)), key, ..AlbumShare::default() };
        self.fetch(ctx, store, inbox);
    }

    fn fetch(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        let key = self.key.clone();
        get(ctx, store, inbox, &format!("api/photos/albums/{}", album_path(&key)), move |v| Got::AlbumMembers(key, v));
        get(ctx, store, inbox, "api/users", Got::AlbumUsers);
    }

    pub fn close(&mut self) {
        self.dialog = None;
    }

    /// Whether the window shows (it has the keys then, not the page under it).
    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn take_members(&mut self, key: &str, v: &Json) {
        if self.dialog.is_some() && key == self.key {
            self.album = Some(v.clone());
            self.load();
        }
    }

    pub fn take_users(&mut self, v: &Json) {
        if self.dialog.is_some() {
            self.users = Some(v.clone());
            self.load();
        }
    }

    fn load(&mut self) {
        let (Some(d), Some(a), Some(u)) = (self.dialog.as_mut(), &self.album, &self.users) else { return };
        if d.loaded {
            return;
        }
        let (with, everyone, owner, you) = people(a, u, &my_username());
        d.owner = Some(owner);
        d.load(with, everyone, None, you);
    }

    /// The server took the changes: say so and close.
    pub fn saved(&mut self, ctx: &egui::Context, key: &str) {
        if key != self.key {
            return;
        }
        if let Some(mut d) = self.dialog.take() {
            let (words, _) = d.saved();
            house::toast(ctx, if words.is_empty() { "Sharing saved" } else { &words });
        }
    }

    pub fn failed(&mut self, e: &str) {
        if let Some(d) = self.dialog.as_mut() {
            if d.loaded {
                d.failed(e);
            } else {
                d.error = Some(e.to_string());
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        let Some(d) = &self.dialog else { return json!({"open": false}) };
        json!({
            "open": true, "loaded": d.loaded, "album": self.key, "you": d.you.word(), "summary": d.summary(),
            "people": self.out.rows.iter().map(|(u, _, _)| json!([u, Kind::Album.word(d.shown_role(u))])).collect::<Vec<_>>(),
            "error": d.error,
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        if self.dialog.is_none() || self.drawn == ctx.cumulative_pass_nr() {
            return;
        }
        self.drawn = ctx.cumulative_pass_nr();
        let Some(d) = self.dialog.as_mut() else { return };
        self.out = d.show(ctx, &Look::DARK, "photos_album_share");
        if let Some(r) = self.out.dialog {
            house::target(ctx, "albumshare:dialog", r);
        }
        for (u, tick, menu) in &self.out.rows {
            house::target(ctx, &format!("albumshare:person:{u}"), tick.union(*menu));
        }
        // Esc belongs to this window only: the album or viewer under it stays open.
        starbase_design::typing::consume_escape(ctx);
        match self.out.event.clone() {
            Some(ShareEvent::Close) => self.dialog = None,
            Some(ShareEvent::Save { people, .. }) => {
                let key = self.key.clone();
                post_get(ctx, store, inbox, &format!("api/photos/albums/{}/members", album_path(&key)), body(&people), move |_| Got::AlbumShared(key));
            }
            Some(ShareEvent::Retry) => {
                *self = AlbumShare { dialog: Some(ShareDialog::new(Kind::Album, &d_name(&self.dialog))), key: self.key.clone(), ..AlbumShare::default() };
                self.fetch(ctx, store, inbox);
            }
            Some(ShareEvent::CopyLink) | None => {}
        }
    }
}

fn d_name(d: &Option<ShareDialog>) -> String {
    d.as_ref().map(|d| d.name.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album() -> Json {
        json!({"role": "manager", "members": [
            {"username": "ann", "name": "Ann", "role": "manager"},
            {"username": "bob", "name": "Bob", "role": "viewer"},
            {"username": "cat", "name": "Cat", "role": "editor"},
        ]})
    }

    fn users() -> Json {
        json!(["ann", "bob", "cat", "dan"].iter().map(|u| json!({"username": u, "name": u, "colour": "#112233"})).collect::<Vec<_>>())
    }

    /// The album's answer: the owner first (the album's owner, not every Manager), my role.
    #[test]
    fn the_album_answer_becomes_the_windows_people() {
        let (with, all, owner, you) = people(&album(), &users(), "cat");
        assert_eq!(owner, "ann");
        assert_eq!(you, Role::Owner, "I am a Manager here");
        assert_eq!(with.iter().map(|p| p.role).collect::<Vec<_>>(), [Some(Role::Owner), Some(Role::Viewer), Some(Role::Editor)]);
        assert_eq!(all.len(), 4);
        assert!(all.iter().any(|p| p.username == "cat" && p.you));
    }

    /// Done sends only the people changed, in the server's album words.
    #[test]
    fn done_sends_only_the_people_changed() {
        let mut d = ShareDialog::new(Kind::Album, "Summer");
        let (with, all, owner, you) = people(&album(), &users(), "ann");
        d.owner = Some(owner);
        d.load(with, all, None, you);
        d.set("bob", Some(Role::Owner));
        d.set("cat", None);
        d.toggle("dan");
        let Some(ShareEvent::Save { people, link }) = d.changes() else { panic!("no save") };
        assert_eq!(link, None);
        assert_eq!(body(&people), json!({"people": {"bob": "manager", "cat": "remove", "dan": "editor"}}));
    }

    /// Esc closes the Share window (always a way back) and uses the key up, so the album page
    /// or viewer drawn after it does not close too.
    #[test]
    fn escape_closes_only_the_share_dialog() {
        use egui_kittest::Harness;
        use std::{cell::Cell, rc::Rc};
        let store = Backend::default();
        let inbox = Inbox::default();
        let mut share = AlbumShare { dialog: Some(ShareDialog::new(Kind::Album, "Summer")), key: "ann/1".into(), ..AlbumShare::default() };
        share.take_members("ann/1", &album());
        share.take_users(&users());
        let under = Rc::new(Cell::new(false));
        let (seen, shown) = (under.clone(), Rc::new(Cell::new(true)));
        let open = shown.clone();
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui(move |ui| {
            share.ui(ui.ctx(), &store, &inbox);
            open.set(share.is_open());
            // The page under the dialog: it would close on an Esc left unused.
            if starbase_design::typing::escape_pressed(ui.ctx()) {
                seen.set(true);
            }
        });
        h.run();
        assert!(shown.get(), "dialog should show before Esc");
        h.key_press(egui::Key::Escape);
        h.run();
        assert!(!shown.get(), "Esc should close the Share dialog");
        assert!(!under.get(), "Esc reached the page under the Share dialog");
    }

    /// A member's album page: Viewers only look, Editors add and remove, Managers also share.
    #[test]
    fn what_each_role_may_do() {
        use super::super::albums::may;
        assert_eq!(may("viewer"), (false, false));
        assert_eq!(may("editor"), (true, false));
        assert_eq!(may("manager"), (true, true));
    }
}

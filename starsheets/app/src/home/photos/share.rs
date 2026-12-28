//! An album's Share window (shared albums, card #69): the ONE Share window of every app
//! (`starbase_design::ui::share_dialog`, card 159 step D) with [`Kind::Album`]. A move only: the
//! roles Viewer, Editor and Manager, the same rule as files (up to your own role, #411), the
//! album's "Anyone signed in with the link can view" switch with Copy link. Save sends one
//! request (`members`) with the people changed here and, if it was changed, the link: the server
//! keeps both or neither (card 550). Only named people with an account on this server. The server side is
//! `crates/server/src/photos/shared_albums.rs`. Photos is always dark, so the window is too.

use serde_json::{Value as Json, json};
use starbase_design::Role;
use starbase_design::ui::Look;
use starbase_design::ui::share_dialog::{Kind, ShareDialog, ShareEvent, ShareOut, SharePerson};

use super::Got;
use super::albums::{Card, Inbox, album_path, get_or, post_get_or};
use crate::house;
use crate::store::Backend;

#[derive(Default)]
pub(in crate::home) struct AlbumShare {
    dialog: Option<ShareDialog>,
    /// The album as OWNER/ID.
    key: String,
    /// Which opening of the window this is: an answer asked for by an earlier one is not its own.
    opening: u64,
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

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
/// The album's link, `…?app=photos&album=OWNER/ID` (my own album's key is just its id).
fn album_link(key: &str) -> String {
    let key = if key.contains('/') { key.to_string() } else { format!("{}/{key}", my_username()) };
    #[cfg(target_arch = "wasm32")]
    let base = web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    let base = String::new();
    let base = base.split(['?', '#']).next().unwrap_or("").to_string();
    format!("{base}?app=photos&album={}", crate::store::enc(&key))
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
    let with: Vec<SharePerson> =
        album["members"].as_array().into_iter().flatten().map(|m| person(m, Some(Role::or_viewer(m["role"].as_str())))).collect();
    let owner = with.first().map(|p| p.username.clone()).unwrap_or_default();
    let everyone = users.as_array().into_iter().flatten().map(|u| person(u, None)).collect();
    (with, everyone, owner, Role::or_viewer(album["role"].as_str()))
}

/// What Save sends: only the people changed in the window, in the server's album words, and the
/// link only when it was switched here. Nobody another Manager added or removed meanwhile is touched.
fn to_send(people: &[(String, &'static str)], link: Option<&'static str>) -> Json {
    let people: serde_json::Map<String, Json> = people.iter().map(|(u, r)| (u.clone(), json!(r))).collect();
    let mut body = json!({ "people": people });
    if let Some(l) = link {
        body["link"] = json!(l != "none");
    }
    body
}

impl AlbumShare {
    /// Opens the window for album `c` and asks for its members and the accounts on this server.
    pub fn open(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox, c: &Card) {
        let owner = if c.owner.is_empty() { my_username() } else { c.owner.clone() };
        let key = format!("{owner}/{}", c.id);
        *self = AlbumShare { dialog: Some(ShareDialog::new(Kind::Album, &c.name)), key, opening: self.opening + 1, ..AlbumShare::default() };
        self.fetch(ctx, store, inbox);
    }

    fn fetch(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        let n = self.opening;
        let failed = move |e| Got::AlbumShareFailed(n, e);
        get_or(ctx, store, inbox, &format!("api/photos/albums/{}", album_path(&self.key)), move |v| Got::AlbumMembers(n, v), failed);
        get_or(ctx, store, inbox, "api/users", move |v| Got::AlbumUsers(n, v), failed);
    }

    pub fn close(&mut self) {
        self.dialog = None;
    }

    /// Whether the window shows (it has the keys then, not the page under it).
    pub fn is_open(&self) -> bool {
        self.dialog.is_some()
    }

    pub fn take_members(&mut self, opening: u64, v: &Json) {
        if self.dialog.is_some() && opening == self.opening {
            self.album = Some(v.clone());
            self.load();
        }
    }

    pub fn take_users(&mut self, opening: u64, v: &Json) {
        if self.dialog.is_some() && opening == self.opening {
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
        let link = a["link"].as_bool().unwrap_or(false).then_some(Role::Viewer);
        d.load(with, everyone, link, you);
    }

    /// The server took the changes: say so and close. What the server adds in `note` (pictures that not
    /// everyone sees) is given back with the words, for Photos' own note (`PhotoMode::say_long`): the next
    /// message of Photos then takes its place.
    pub fn saved(&mut self, ctx: &egui::Context, opening: u64, answer: &Json) -> Option<String> {
        if opening != self.opening {
            return None;
        }
        if let Some(mut d) = self.dialog.take() {
            let (words, _) = d.saved();
            let words = if words.is_empty() { "Sharing saved" } else { &words };
            match answer["note"].as_str() {
                Some(note) => return Some(with_note(words, note)),
                None => house::toast(ctx, words),
            }
        }
        None
    }

    /// A request of this window failed (its reads, or its save): said in it. False when that
    /// window is gone: an answer of an earlier opening never touches the one shown now.
    pub fn failed(&mut self, opening: u64, e: &str) -> bool {
        let Some(d) = self.dialog.as_mut().filter(|_| opening == self.opening) else { return false };
        if d.loaded {
            d.failed(e);
        } else {
            d.error = Some(e.to_string());
        }
        true
    }

    #[cfg(any(test, target_arch = "wasm32"))]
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
        if let Some((words, r)) = self.out.copy_says {
            house::target(ctx, words, r);
        }
        for (u, tick, menu) in &self.out.rows {
            house::target(ctx, &format!("albumshare:person:{u}"), tick.union(*menu));
        }
        // Esc belongs to this window only: the album or viewer under it stays open.
        starbase_design::typing::consume_escape(ctx);
        match self.out.event.clone() {
            Some(ShareEvent::Close) => self.dialog = None,
            Some(ShareEvent::Save { people, link }) => {
                let n = self.opening;
                let url = format!("api/photos/albums/{}/members", album_path(&self.key));
                post_get_or(ctx, store, inbox, &url, to_send(&people, link), move |v| Got::AlbumShared(n, v), move |e| Got::AlbumShareFailed(n, e));
            }
            Some(ShareEvent::Retry) => {
                *self = AlbumShare {
                    dialog: Some(ShareDialog::new(Kind::Album, &d_name(&self.dialog))),
                    key: self.key.clone(),
                    opening: self.opening + 1,
                    ..AlbumShare::default()
                };
                self.fetch(ctx, store, inbox);
            }
            Some(ShareEvent::CopyLink) => {
                // The album's address (as before): Photos opens it by OWNER/ID.
                d.link_url = album_link(&self.key);
                starbase_design::copy_out::button(ctx, "link", &d.link_url);
            }
            None => {}
        }
    }
}

/// What was done, and then the server's note about it.
pub(super) fn with_note(words: &str, note: &str) -> String {
    format!("{}. {note}", words.trim_end_matches('.'))
}

fn d_name(d: &Option<ShareDialog>) -> String {
    d.as_ref().map(|d| d.name.clone()).unwrap_or_default()
}

#[cfg(test)]
#[path = "share_tests.rs"]
mod share_tests;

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

    /// Save sends the people changed here and nobody else; the link only when it was switched.
    #[test]
    fn save_sends_only_the_changes() {
        let mut d = ShareDialog::new(Kind::Album, "Summer");
        let mut a = album();
        a["link"] = json!(true);
        let (with, all, owner, you) = people(&a, &users(), "ann");
        d.owner = Some(owner);
        d.load(with, all, a["link"].as_bool().unwrap().then_some(Role::Viewer), you);
        assert_eq!(d.link, Some(Role::Viewer), "the link switch loads on");
        d.set("bob", Some(Role::Owner));
        d.set("cat", None);
        d.add("dan");
        let sent = |d: &ShareDialog| match d.changes() {
            Some(ShareEvent::Save { people, link }) => to_send(&people, link),
            e => panic!("{e:?}"),
        };
        let people = json!({"bob": "manager", "cat": "remove", "dan": "viewer"});
        assert_eq!(sent(&d), json!({"people": people}));
        d.link = None;
        assert_eq!(sent(&d), json!({"people": people, "link": false}));
        assert!(album_link("ann/1").starts_with("?app=photos&album=ann"), "{}", album_link("ann/1"));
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
        share.take_members(0, &album());
        share.take_users(0, &users());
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

    /// A member's album page: Viewers only look, Editors add and remove, Editors and Managers share.
    #[test]
    fn what_each_role_may_do() {
        use super::super::albums::may;
        assert_eq!(may("viewer"), (false, false));
        assert_eq!(may("editor"), (true, false));
        assert_eq!(may("manager"), (true, true));
    }
}

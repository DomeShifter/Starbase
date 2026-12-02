//! An album's Share dialog (shared albums, card #69): the look of the Drive Share dialog
//! (`crate::share`), with the album roles Manager, Editor and Viewer and no "anyone with the
//! link". Only named people with an account on this server. The server side is
//! `crates/server/src/photos/shared_albums.rs` (`POST albums/OWNER/ID/members`).

use egui::RichText;
use serde_json::{Value as Json, json};

use super::Got;
use super::albums::{Card, Inbox, Member, album_path, get, members, post};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// The roles as shown, then as the server says them. "Remove access" takes a person off.
const ROLES: [&str; 4] = ["Viewer", "Editor", "Manager", "Remove access"];
const ROLE_NAMES: [&str; 4] = ["viewer", "editor", "manager", "remove"];

fn role_index(r: &str) -> usize {
    ROLE_NAMES.iter().position(|n| *n == r).unwrap_or(0)
}

/// One account on this server (for "Add people").
#[derive(Clone, Debug, Default)]
struct User {
    username: String,
    name: String,
    // Only the web build draws avatars (the native build is for tests).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    colour: String,
}

#[derive(Default)]
pub(in crate::home) struct AlbumShare {
    open: bool,
    /// The album as OWNER/ID and its name.
    key: String,
    name: String,
    loaded: bool,
    /// The owner first (always a Manager, can't be changed), then the members as shown.
    people: Vec<Member>,
    /// Role picks per person (index in ROLES).
    picks: Vec<usize>,
    users: Vec<User>,
    add: usize,
    add_role: usize,
    /// "Anyone signed in with the link can view" (card 127 step 10), as the server has it.
    link: bool,
    error: Option<String>,
    /// The pass it was last drawn in (the library and the album tab both draw it; once a pass).
    drawn: u64,
}

/// The member list sent to the server: everyone but the owner (first) and the people removed.
fn to_send(people: &[Member], picks: &[usize]) -> Json {
    let list: Vec<Json> = people.iter().zip(picks).skip(1).filter(|(_, i)| **i < 3).map(|(p, i)| json!([p.username, ROLE_NAMES[*i]])).collect();
    json!({ "members": list })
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

impl AlbumShare {
    /// Opens the dialog for album `c` and asks for its members and the accounts on this server.
    pub fn open(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox, c: &Card) {
        let owner = if c.owner.is_empty() { my_username() } else { c.owner.clone() };
        let key = format!("{owner}/{}", c.id);
        *self = AlbumShare { open: true, key: key.clone(), name: c.name.clone(), ..AlbumShare::default() };
        get(ctx, store, inbox, &format!("api/photos/albums/{}", album_path(&key)), move |v| Got::AlbumMembers(key, v));
        get(ctx, store, inbox, "api/users", Got::AlbumUsers);
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Whether the dialog shows (it has the keys then, not the page under it).
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn take_members(&mut self, key: &str, v: &Json) {
        if self.open && key == self.key {
            self.people = members(v);
            self.picks = self.people.iter().map(|p| role_index(&p.role)).collect();
            self.link = v["link"].as_bool().unwrap_or(false);
            self.loaded = true;
        }
    }

    pub fn take_users(&mut self, v: &Json) {
        self.users = v
            .as_array()
            .into_iter()
            .flatten()
            .map(|u| User {
                username: u["username"].as_str().unwrap_or("").into(),
                name: u["name"].as_str().unwrap_or("").into(),
                colour: u["colour"].as_str().unwrap_or("#5F6368").into(),
            })
            .collect();
    }

    pub fn failed(&mut self, e: &str) {
        if self.open {
            self.error = Some(e.to_string());
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        json!({
            "open": self.open, "loaded": self.loaded, "album": self.key, "link": self.link,
            "people": self.people.iter().zip(&self.picks).map(|(p, i)| json!([p.username, ROLE_NAMES[*i]])).collect::<Vec<_>>(),
            "error": self.error,
        })
    }

    pub fn ui(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        if !self.open || self.drawn == ctx.cumulative_pass_nr() {
            return;
        }
        self.drawn = ctx.cumulative_pass_nr();
        let (mut close, mut save) = (false, false);
        let title = format!("Share \"{}\"", self.name);
        house::dialog(ctx, "photos_album_share", 520.0, &title, None, |ui| {
            house::target(ctx, "albumshare:dialog", egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), 24.0)));
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).size(house::NOTE).color(house::ERROR));
            }
            if !self.loaded {
                house::note(ui, "Loading…");
                if house::actions_in(ui, &["Close"], house::BLUE).is_some() {
                    close = true;
                }
                return;
            }
            let others: Vec<User> = self.users.iter().filter(|u| !self.people.iter().any(|p| p.username == u.username)).cloned().collect();
            if others.is_empty() {
                house::section(ui, "Add people");
                house::note(ui, "Everyone with an account on this server is on the list below.");
            } else {
                house::section(ui, "Add people");
                house::note(ui, "People with an account on this server.");
                ui.horizontal(|ui| {
                    let labels: Vec<String> = others.iter().map(|u| format!("{} ({})", u.name, u.username)).collect();
                    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                    self.add = self.add.min(refs.len().saturating_sub(1));
                    house::select(ui, "albumshare_add", 250.0, &mut self.add, &refs, &[]);
                    house::select(ui, "albumshare_add_role", 110.0, &mut self.add_role, &ROLES[..3], &[]);
                    let r = ui.add(house::secondary_in("Add", house::BLUE));
                    house::target(ctx, "albumshare:add", r.rect);
                    if r.clicked()
                        && let Some(u) = others.get(self.add)
                    {
                        let i = self.add_role.min(2);
                        self.people.push(Member { username: u.username.clone(), name: u.name.clone(), role: ROLE_NAMES[i].into() });
                        self.picks.push(i);
                    }
                });
            }
            house::gap(ui);
            house::section(ui, "People with access");
            for (i, p) in self.people.iter().enumerate() {
                let row = ui.horizontal(|ui| {
                    // The avatar module is web-only (the native build is for tests).
                    #[cfg(target_arch = "wasm32")]
                    {
                        let colour = self.users.iter().find(|u| u.username == p.username).map_or("#5F6368", |u| u.colour.as_str());
                        crate::avatar::show(ui, &p.username, &p.name, colour, 30.0);
                    }
                    ui.add_space(house::S);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(&p.name).size(house::BODY).color(theme::text()));
                        house::note(ui, &p.username);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if i == 0 {
                            house::note(ui, "Owner");
                        } else {
                            house::select(ui, &format!("albumshare_role_{}", p.username), 150.0, &mut self.picks[i], &ROLES, &[2]);
                        }
                    });
                });
                house::target(ctx, &format!("albumshare:person:{}", p.username), row.response.rect);
                ui.add_space(house::XS);
            }
            house::gap(ui);
            house::note(ui, "Viewers see the pictures. Editors also add and remove pictures. Managers also rename the album and share it.");
            house::note(ui, "Your folders are never shown to the people you share with.");
            ui.add_space(house::S);
            let r = ui.checkbox(&mut self.link, "Anyone signed in with the link can view");
            house::target(ctx, "albumshare:link", r.rect);
            if self.link {
                // The album's address (as Drive's Copy link): Photos opens it by OWNER/ID.
                let r = ui.add(house::secondary_in("Copy link", house::BLUE));
                house::target(ctx, "albumshare:copy", r.rect);
                if r.clicked() {
                    #[cfg(target_arch = "wasm32")]
                    if let Some(w) = web_sys::window() {
                        let _ = w.navigator().clipboard().write_text(&album_link(&self.key));
                    }
                    house::toast(ctx, "Link copied");
                }
                house::note(ui, "Anyone you send it to signs in here first. Press Done to switch the link on.");
            }
            match house::actions_in(ui, &["Cancel", "Done"], house::BLUE) {
                Some(0) => close = true,
                Some(_) => save = true,
                None => {}
            }
        });
        // Esc closes this dialog only: the key is used up, so the album or viewer under it stays.
        if !save && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close = true;
        }
        if save {
            post(ctx, store, inbox, &format!("api/photos/albums/{}/settings", album_path(&self.key)), json!({ "link": self.link }));
            post(ctx, store, inbox, &format!("api/photos/albums/{}/members", album_path(&self.key)), to_send(&self.people, &self.picks));
            house::toast(ctx, "Sharing saved");
            close = true;
        }
        if close {
            self.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(u: &str, r: &str) -> Member {
        Member { username: u.into(), name: u.into(), role: r.into() }
    }

    /// The owner is never sent; "Remove access" leaves a person out; the rest keep their role.
    #[test]
    fn the_member_list_sent_skips_the_owner_and_the_removed() {
        let people = [m("ann", "manager"), m("bob", "viewer"), m("cat", "editor"), m("dan", "viewer")];
        let picks = [2, 0, 3, 2];
        assert_eq!(to_send(&people, &picks), json!({"members": [["bob", "viewer"], ["dan", "manager"]]}));
    }

    /// Esc closes the Share dialog (always a way back) and uses the key up, so the album page
    /// or viewer drawn after it does not close too.
    #[test]
    fn escape_closes_only_the_share_dialog() {
        use egui_kittest::Harness;
        use std::{cell::Cell, rc::Rc};
        let store = Backend::default();
        let inbox = Inbox::default();
        let mut share = AlbumShare {
            open: true,
            loaded: true,
            name: "Summer".into(),
            people: vec![m("ann", "manager")],
            picks: vec![0],
            ..AlbumShare::default()
        };
        let under = Rc::new(Cell::new(false));
        let (seen, shown) = (under.clone(), Rc::new(Cell::new(true)));
        let open = shown.clone();
        let mut h = Harness::builder().with_size(egui::vec2(800.0, 600.0)).build_ui(move |ui| {
            share.ui(ui.ctx(), &store, &inbox);
            open.set(share.is_open());
            // The page under the dialog: it would close on an Esc left unused.
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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

    #[test]
    fn roles_read_back_to_their_choice() {
        assert_eq!(ROLES[role_index("manager")], "Manager");
        assert_eq!(ROLES[role_index("editor")], "Editor");
        assert_eq!(ROLES[role_index("viewer")], "Viewer");
        assert_eq!(role_index("strange"), 0);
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

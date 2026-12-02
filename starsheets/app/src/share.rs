//! The Share dialog (live editing step 4), as in Google Sheets: who has access to this file
//! (owner, can edit, can view), adding people with an account on this server, and general
//! access: restricted, or anyone with the link (signed in here) can view or edit.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use egui::{RichText, vec2};
use serde_json::{Value as Json, json};

use crate::account::Me;
use crate::files::{Method, fetch};
use crate::house;
use crate::theme;

/// Asks for the Share dialog (the Share button sets it in egui memory).
pub const REQUEST: &str = "starsheets_share_request";
/// Set when the Share dialog saved a change: the home screen lists again (its "Sharing" view and
/// the shared marks then show the change at once).
pub const SAVED: &str = "starsheets_share_saved";
/// Asks for the Share dialog for something on the home screen: (sharing url, page link, name).
const ITEM_REQUEST: &str = "starsheets_share_item";

/// Opens the Share dialog for a file (by id) or a folder (by path) from the home screen.
pub fn share_item(ctx: &egui::Context, folder: bool, key: &str, name: &str) {
    let (url, link) = if folder {
        (format!("api/folders/sharing?path={}", crate::files::enc(key)), format!("?dir={}", crate::files::enc(key)))
    } else {
        (format!("api/files/{key}/sharing"), format!("?file={key}"))
    };
    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(ITEM_REQUEST), (url, link, name.to_string())));
}

thread_local! {
    /// Whether the open file can be shared (signed in, and it's on the server).
    static SHAREABLE: Cell<bool> = const { Cell::new(false) };
}

pub fn can_share() -> bool {
    SHAREABLE.with(Cell::get)
}

#[derive(Clone)]
struct Person {
    username: String,
    name: String,
    colour: String,
    role: String,
}

/// The public link of a file (anyone, even signed out): the server's `public` object.
#[derive(Default)]
struct Public {
    on: bool,
    token: String,
    expires: String,
    no_download: bool,
    has_password: bool,
}

enum Reply {
    Loaded { people: Vec<Person>, link: String, you: String, keep_location: bool, public: Public },
    Users(Vec<Me>),
    Saved,
    Error(String),
}

/// Commenter is for documents (Starbase Docs); a spreadsheet treats a commenter as a viewer.
const ROLES: [&str; 4] = ["Viewer", "Commenter", "Editor", "Remove access"];
/// What each of ROLES is called on the server.
const ROLE_NAMES: [&str; 4] = ["view", "comment", "edit", "remove"];
const LINKS: [&str; 4] = [
    "Restricted: only people added can open it",
    "Anyone with the link can view",
    "Anyone with the link can comment",
    "Anyone with the link can edit",
];
const LINK_NAMES: [&str; 4] = ["none", "view", "comment", "edit"];

fn role_index(r: &str) -> usize {
    ROLE_NAMES.iter().position(|n| *n == r).unwrap_or(0)
}

#[derive(Default)]
pub struct Share {
    inbox: Rc<RefCell<Vec<Reply>>>,
    open: bool,
    /// Where its sharing is read and saved, and the link people are given ("?file=…").
    url: String,
    page: String,
    name: String,
    loaded: bool,
    people: Vec<Person>,
    /// Role picks per person (index in ROLES), as shown.
    picks: Vec<usize>,
    link: usize,
    public: Public,
    /// The password box: empty keeps the old password.
    public_password: String,
    public_no_password: bool,
    /// "Remove location when sharing" is ticked (the default).
    remove_location: bool,
    you: String,
    users: Vec<Me>,
    add: usize,
    add_role: usize,
    error: Option<String>,
    copied: bool,
    busy: bool,
    /// Share was pressed on a spreadsheet not saved yet: it is being saved, and the dialog opens
    /// once it is on the server.
    pending: bool,
}

fn call(
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: String,
    body: Option<Json>,
    then: impl FnOnce(Json) -> Reply + 'static,
) {
    let (inbox, ctx) = (inbox.clone(), ctx.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let reply = match fetch(method, &url, body.map(|b| serde_json::to_vec(&b).unwrap_or_default()), None).await {
            Ok((s, _, bytes)) => {
                let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                if s < 400 { then(v) } else { Reply::Error(crate::home::said(&v, s)) }
            }
            Err(e) => Reply::Error(e),
        };
        inbox.borrow_mut().push(reply);
        ctx.request_repaint();
    });
}

fn loaded(v: Json) -> Reply {
    let people = v["people"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Person {
            username: p["username"].as_str().unwrap_or("").into(),
            name: p["name"].as_str().unwrap_or("").into(),
            colour: p["colour"].as_str().unwrap_or("#5F6368").into(),
            role: p["role"].as_str().unwrap_or("view").into(),
        })
        .collect();
    Reply::Loaded {
        people,
        link: v["link"].as_str().unwrap_or("none").into(),
        you: v["you"].as_str().unwrap_or("view").into(),
        keep_location: v["keep_location"].as_bool().unwrap_or(false),
        public: Public {
            on: v["public"]["on"].as_bool().unwrap_or(false),
            token: v["public"]["token"].as_str().unwrap_or("").into(),
            expires: v["public"]["expires"].as_str().unwrap_or("").into(),
            no_download: v["public"]["no_download"].as_bool().unwrap_or(false),
            has_password: v["public"]["has_password"].as_bool().unwrap_or(false),
        },
    }
}

impl Share {
    pub fn logic(&mut self, app: &gridcraft_ui_egui::SheetApp, ctx: &egui::Context, files: &crate::files::Files) {
        let file = files.linked().filter(|(doc, _)| app.session.active().is_some_and(|d| d.uid == *doc));
        // Signed in is enough: a spreadsheet not saved yet (even an empty one) is saved first.
        let signed_in = crate::account::me().is_some();
        SHAREABLE.with(|s| s.set(signed_in && app.session.active().is_some()));
        let item = ctx.data_mut(|m| m.remove_temp::<(String, String, String)>(egui::Id::unique(ITEM_REQUEST)));
        let mut asked = ctx.data_mut(|m| m.remove_temp::<()>(egui::Id::unique(REQUEST))).is_some();
        if asked && file.is_none() && signed_in {
            self.pending = true;
            ctx.data_mut(|m| m.insert_temp(egui::Id::unique(crate::files::SAVE_NOW), ()));
        }
        if self.pending && file.is_some() {
            self.pending = false;
            asked = true;
        }
        if !signed_in {
            self.pending = false;
        }
        let target = match (item, file) {
            (Some(t), _) => Some(t),
            (None, Some((_, id))) if asked => {
                Some((format!("api/files/{id}/sharing"), format!("?file={id}"), app.session.active().map(|d| d.title.clone()).unwrap_or_default()))
            }
            _ => None,
        };
        if let Some((url, page, name)) = target {
            *self = Share { inbox: self.inbox.clone(), open: true, url: url.clone(), page, name, remove_location: true, ..Share::default() };
            call(&self.inbox, ctx, Method::Get, url, None, loaded);
            call(&self.inbox, ctx, Method::Get, "api/users".into(), None, |v| {
                Reply::Users(
                    v.as_array()
                        .into_iter()
                        .flatten()
                        .map(|u| Me {
                            username: u["username"].as_str().unwrap_or("").into(),
                            name: u["name"].as_str().unwrap_or("").into(),
                            colour: u["colour"].as_str().unwrap_or("").into(),
                            owner: false,
                            version: String::new(),
                        })
                        .collect(),
                )
            });
        }
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            self.busy = false;
            match r {
                Reply::Loaded { people, link, you, keep_location, public } => {
                    self.public = public;
                    self.public_password.clear();
                    self.public_no_password = false;
                    self.remove_location = !keep_location;
                    self.picks = people.iter().map(|p| role_index(&p.role)).collect();
                    self.people = people;
                    self.link = LINK_NAMES.iter().position(|n| *n == link).unwrap_or(0);
                    self.you = you;
                    self.loaded = true;
                }
                Reply::Users(u) => self.users = u,
                Reply::Saved => {
                    self.open = false;
                    ctx.data_mut(|m| m.insert_temp(egui::Id::unique(SAVED), true));
                    house::toast(ctx, "Sharing saved");
                }
                Reply::Error(e) => self.error = Some(e),
            }
        }
    }

    fn link_url(&self) -> String {
        let base = web_sys::window().and_then(|w| w.location().href().ok()).unwrap_or_default();
        let base = base.split(['?', '#']).next().unwrap_or("").to_string();
        format!("{base}{}", self.page)
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        house::show_toast(ctx);
        if !self.open {
            return;
        }
        let mut close = false;
        let mut cancel = false;
        let mut save = false;
        let owner = starbase_design::Role::or_viewer(Some(&self.you)).can_share();
        let title = format!("Share \"{}\"", self.name);
        // Google's (and Starbase Docs') share dialog: blue buttons, no ✕ (Cancel and Done close it).
        house::dialog(ctx, "starsheets_share", 520.0, &title, None, |ui| {
            // For tests: the dialog is open (its top-left corner area), whatever it has loaded.
            house::target(ctx, "share:dialog", egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), 24.0)));
            if !self.loaded {
                house::note(ui, "Loading…");
                if let Some(e) = &self.error {
                    ui.label(RichText::new(e).size(house::NOTE).color(house::ERROR));
                }
                if house::actions_in(ui, &["Close"], house::BLUE).is_some() {
                    close = true;
                }
                return;
            }
            // Add people: everyone with an account here who isn't on the list yet.
            let others: Vec<Me> = self.users.iter().filter(|u| !self.people.iter().any(|p| p.username == u.username)).cloned().collect();
            if owner && others.is_empty() {
                house::section(ui, "Add people");
                house::note(ui, "Everyone with an account on this server is on the list below.");
                house::gap(ui);
            }
            if owner && !others.is_empty() {
                house::section(ui, "Add people");
                ui.horizontal(|ui| {
                    let labels: Vec<String> = others.iter().map(|u| format!("{} ({})", u.name, u.username)).collect();
                    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                    self.add = self.add.min(refs.len().saturating_sub(1));
                    house::select(ui, "starsheets_share_add", 250.0, &mut self.add, &refs, &[]);
                    house::select(ui, "starsheets_share_add_role", 110.0, &mut self.add_role, &ROLES[..3], &[]);
                    if ui.add(house::secondary_in("Add", house::BLUE)).clicked()
                        && let Some(u) = others.get(self.add)
                    {
                        self.people.push(Person {
                            username: u.username.clone(),
                            name: u.name.clone(),
                            colour: u.colour.clone(),
                            role: ROLE_NAMES[self.add_role.min(2)].into(),
                        });
                        self.picks.push(self.add_role);
                    }
                });
                house::gap(ui);
            }
            house::section(ui, "People with access");
            for (i, p) in self.people.iter().enumerate() {
                ui.horizontal(|ui| {
                    crate::avatar::show(ui, &p.username, &p.name, &p.colour, 30.0);
                    ui.add_space(house::S);
                    ui.vertical(|ui| {
                        // Name and user name close together, as in Docs.
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(&p.name).size(house::BODY).color(theme::text()));
                        house::note(ui, &p.username);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if starbase_design::Role::or_viewer(Some(&p.role)).is_owner() {
                            house::note(ui, "Owner");
                        } else if owner {
                            house::select(ui, &format!("starsheets_share_role_{i}"), 150.0, &mut self.picks[i], &ROLES, &[2]);
                        } else {
                            house::note(ui, ROLES[role_index(&p.role).min(2)]);
                        }
                    });
                });
                ui.add_space(house::XS);
            }
            house::gap(ui);
            house::section(ui, "General access");
            house::note(ui, "\"Anyone\" means anyone with an account on this server.");
            if owner {
                house::select(ui, "starsheets_share_link", 400.0, &mut self.link, &LINKS, &[0]);
            } else {
                house::text(ui, LINKS[self.link]);
                house::note(ui, "Only the owner can change who has access.");
            }
            // Photos: where they were taken stays home unless the owner says otherwise.
            ui.add_enabled(owner, egui::Checkbox::new(&mut self.remove_location, "Remove location when sharing")).on_hover_text(
                "Photos other people download, or open through the link, are sent without where they were taken. Your own downloads keep it.",
            );
            if !self.url.contains("/folders/") {
                house::gap(ui);
                house::label(ui, "Public link", "Anyone with this address can open the file, signed in or not.");
                let r = ui.add_enabled(owner, egui::Checkbox::new(&mut self.public.on, "Anyone on the internet with the link can open it"));
                house::target(ctx, "public:on", r.rect);
                if let Some(n) = crate::home::public_note(self.public.on) {
                    house::note(ui, n);
                }
                if self.public.on {
                    ui.horizontal(|ui| {
                        house::text(ui, "Expires on");
                        let r = ui
                            .add_sized(vec2(120.0, house::FIELD_HEIGHT), house::field(&mut self.public.expires, house::BODY).hint_text("2027-01-31"));
                        house::target(ctx, "public:expires", r.rect);
                        house::note(ui, "Leave empty for no expiry.");
                    });
                    let r = ui.add_enabled(owner, egui::Checkbox::new(&mut self.public.no_download, "View only: hide download, print and copy"));
                    house::target(ctx, "public:view_only", r.rect);
                    ui.horizontal(|ui| {
                        house::text(ui, "Password");
                        let hint = if self.public.has_password { "Set. Type a new one to change it." } else { "None" };
                        let r = ui.add_sized(vec2(220.0, house::FIELD_HEIGHT), house::field(&mut self.public_password, house::BODY).hint_text(hint));
                        house::target(ctx, "public:password", r.rect);
                        if self.public.has_password {
                            ui.checkbox(&mut self.public_no_password, "Remove password");
                        }
                    });
                    if !self.public.token.is_empty() {
                        let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
                        let mut url = format!("{origin}/api/public/{}", self.public.token);
                        ui.horizontal(|ui| {
                            let width = ui.available_width() - 104.0 - house::S;
                            ui.add_sized(vec2(width, house::FIELD_HEIGHT), house::field(&mut url, house::BODY));
                            let r = ui.add(house::secondary_in("Copy public link", house::BLUE).min_size(vec2(104.0, house::BUTTON_HEIGHT)));
                            house::target(ctx, "Copy public link", r.rect);
                            if r.clicked() {
                                if let Some(w) = web_sys::window() {
                                    let _ = w.navigator().clipboard().write_text(&url);
                                }
                                house::toast(ctx, "Public link copied");
                            }
                        });
                    } else {
                        house::note(ui, "Press Done to create the link.");
                    }
                }
            }
            house::gap(ui);
            // The sign-in link is not a public address: say so, so it never looks like one.
            house::note(ui, crate::home::SIGN_IN_LINK);
            ui.horizontal(|ui| {
                let mut url = self.link_url();
                // The link box fills the row beside Copy link and is as tall as the buttons.
                let width = ui.available_width() - 104.0 - house::S;
                ui.add_sized(vec2(width, house::FIELD_HEIGHT), house::field(&mut url, house::BODY));
                let copy = house::secondary_in(if self.copied { "Copied" } else { "Copy link" }, house::BLUE);
                if ui.add(copy.min_size(vec2(104.0, house::BUTTON_HEIGHT))).clicked() {
                    if let Some(w) = web_sys::window() {
                        let _ = w.navigator().clipboard().write_text(&url);
                    }
                    self.copied = true;
                    house::toast(ctx, "Link copied");
                }
            });
            if self.copied {
                house::note(ui, "Link copied. Anyone you send it to signs in here first.");
            }
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).size(house::NOTE).color(house::ERROR));
            }
            let labels: &[&str] = if owner { &["Cancel", "Done"] } else { &["Done"] };
            match house::actions_in(ui, labels, house::BLUE) {
                Some(i) if owner && i == 1 => save = true,
                Some(_) => cancel = true,
                None => {}
            }
        });
        if close || cancel || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
        } else if save && !self.busy {
            self.busy = true;
            let mut people = serde_json::Map::new();
            for (p, pick) in self.people.iter().zip(&self.picks) {
                if !starbase_design::Role::or_viewer(Some(&p.role)).is_owner() {
                    people.insert(p.username.clone(), json!(ROLE_NAMES[(*pick).min(3)]));
                }
            }
            let link = LINK_NAMES[self.link.min(3)];
            let mut body = json!({ "people": people, "link": link, "keep_location": !self.remove_location });
            if !self.url.contains("/folders/") {
                let mut public = json!({ "on": self.public.on, "expires": self.public.expires.trim(), "no_download": self.public.no_download });
                if self.public_no_password {
                    public["password"] = json!("");
                } else if !self.public_password.is_empty() {
                    public["password"] = json!(self.public_password);
                }
                body["public"] = public;
            }
            call(&self.inbox, ctx, Method::Post, self.url.clone(), Some(body), |_| Reply::Saved);
        }
    }
}

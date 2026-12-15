//! The owner-only extras of the shared Share window (card 159 step B): the Public link (anyone on
//! the internet, expiry, password, view only) for Sheets and Drive files. It sits under General
//! access (inside "Link settings" on a short window). Nothing here talks to the server: the app
//! reads [`ShareDialog::public_change`] when Done sends a [`super::share_dialog::ShareEvent::Save`].

use egui::{Rect, RichText, Ui, vec2};

use super::share_dialog::ShareDialog;
use super::{Look, secondary_button, toggle_switch};
use crate::current::{space, text};

/// A file's public link as the server has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicLink {
    pub on: bool,
    /// "YYYY-MM-DD", empty = never.
    pub expires: String,
    /// View only: hide download, print and copy.
    pub no_download: bool,
    pub has_password: bool,
    /// The full address (empty until the server made one).
    pub url: String,
}

/// What Done sends for the public link (only when it changed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicSave {
    pub on: bool,
    pub expires: String,
    pub no_download: bool,
    /// `Some("")` removes the password, `Some(x)` sets it, `None` keeps it.
    pub password: Option<String>,
}

/// The public-link part of the window, as edited.
#[derive(Clone, Debug, Default)]
pub struct PublicDraft {
    pub start: PublicLink,
    pub now: PublicLink,
    /// The password box: empty keeps the old password.
    pub password: String,
    pub remove_password: bool,
}

/// Where the extras were drawn, for test hooks.
#[derive(Clone, Debug, Default)]
pub struct ExtrasOut {
    pub public_switch: Option<Rect>,
    pub expires: Option<Rect>,
    pub password: Option<Rect>,
    pub remove_password: Option<Rect>,
    pub view_only: Option<Rect>,
    pub copy_public: Option<Rect>,
    /// The public address box.
    pub address: Option<Rect>,
    pub expires_label: Option<Rect>,
    pub password_label: Option<Rect>,
}

/// Below this width the address and its Copy button stack.
const WRAP_BELOW: f32 = 330.0;
/// The hint in the empty Expires box (it must fit the box whole).
pub const EXPIRES_HINT: &str = "Never";
pub const PUBLIC_ON: &str = "On: anyone on the internet with the link can open it";
pub const PUBLIC_OFF: &str = "Off: nobody outside this server can open it";

/// A label and its box on one 28 px row, so the label sits on its box's line: (label cell, box area).
fn pair(ui: &mut Ui, label_w: f32, box_w: f32) -> (Rect, Rect) {
    let (row, _) = ui.allocate_exact_size(vec2(label_w + space::S + box_w, 28.0), egui::Sense::hover());
    let l = Rect::from_min_size(row.min, vec2(label_w, 28.0));
    let b = Rect::from_min_size(egui::pos2(row.min.x + label_w + space::S, row.min.y), vec2(box_w, 28.0));
    (l, b)
}

/// A label drawn in `cell` (vertically centred) without moving the layout's cursor.
fn label_at(ui: &mut Ui, look: &Look, cell: Rect, text_: &str) -> Rect {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.label(RichText::new(text_).size(text::BODY).color(look.text)).rect
}

impl PublicLink {
    /// Reads the server's `public` object (`GET …/sharing`); `origin` is the page's own address
    /// ("https://host"), put before `/api/public/<token>`. One reader for every app (card 355).
    pub fn from_reply(p: &serde_json::Value, origin: &str) -> PublicLink {
        let token = p["token"].as_str().unwrap_or("");
        PublicLink {
            on: p["on"].as_bool().unwrap_or(false),
            expires: p["expires"].as_str().unwrap_or("").into(),
            no_download: p["no_download"].as_bool().unwrap_or(false),
            has_password: p["has_password"].as_bool().unwrap_or(false),
            url: if token.is_empty() { String::new() } else { format!("{origin}/api/public/{token}") },
        }
    }
}

impl PublicSave {
    /// The `public` object of the POST body: password only when it is being set or removed.
    pub fn to_json(&self) -> serde_json::Value {
        let mut o = serde_json::json!({ "on": self.on, "expires": self.expires, "no_download": self.no_download });
        if let Some(pw) = &self.password {
            o["password"] = serde_json::json!(pw);
        }
        o
    }
}

impl ShareDialog {
    /// The owner-only extras from the server: the public link (`None` = this item has none, e.g. a
    /// folder).
    pub fn load_extras(&mut self, public: Option<PublicLink>) {
        // Folders have no public link (James 14 Dec): whatever the app sends, the row is never drawn.
        let public = public.filter(|_| self.kind.has_public_link());
        self.public = public.map(|p| PublicDraft { start: p.clone(), now: p, ..PublicDraft::default() });
    }

    /// Only the owner changes the public link (server rule).
    pub fn may_set_extras(&self) -> bool {
        self.you.is_owner()
    }

    /// The public-link change Done sends, if any.
    pub fn public_change(&self) -> Option<PublicSave> {
        let p = self.public.as_ref()?;
        let password = if p.remove_password && p.start.has_password {
            Some(String::new())
        } else if !p.password.is_empty() {
            Some(p.password.clone())
        } else {
            None
        };
        let n = &p.now;
        let same = n.on == p.start.on && n.expires.trim() == p.start.expires && n.no_download == p.start.no_download;
        (!same || password.is_some()).then(|| PublicSave { on: n.on, expires: n.expires.trim().to_string(), no_download: n.no_download, password })
    }

    /// The reverse of the extras about to be saved (for Undo). A password set now is removed; an
    /// old password can't be brought back.
    pub fn extras_undo(&self) -> Option<PublicSave> {
        self.public_change().and(self.public.as_ref()).map(|p| PublicSave {
            on: p.start.on,
            expires: p.start.expires.clone(),
            no_download: p.start.no_download,
            password: (!p.start.has_password && !p.password.is_empty()).then(String::new),
        })
    }

    /// Whether the extras changed (part of [`ShareDialog::has_changes`]).
    pub fn extras_changed(&self) -> bool {
        self.public_change().is_some()
    }

    /// The summary words for the extras ("Public link changed").
    pub fn extras_summary(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if self.public_change().is_some() {
            parts.push("Public link changed".to_string());
        }
        parts
    }

    /// Draws the extras under General access.
    pub(crate) fn show_extras(&mut self, ui: &mut Ui, look: &Look, out: &mut ExtrasOut) {
        let owner = self.may_set_extras();
        let Some(p) = self.public.as_mut() else { return };
        if !owner {
            // Co-editors see whether it is on, never the controls (mockup 4).
            if p.now.on {
                ui.add_space(space::S);
                ui.label(RichText::new("Public link: on (only the owner can change it)").size(text::NOTE).color(look.dim));
            }
            return;
        }
        ui.add_space(space::S);
        let r = toggle_switch(ui, look, p.now.on, "Public link", true);
        if r.clicked() {
            p.now.on = !p.now.on;
        }
        out.public_switch = Some(r.rect);
        ui.label(RichText::new(if p.now.on { PUBLIC_ON } else { PUBLIC_OFF }).size(text::NOTE).color(look.dim));
        if !p.now.on {
            return;
        }
        if p.now.url.is_empty() {
            ui.label(RichText::new("Press Save to create the link.").size(text::NOTE).color(look.dim));
        } else {
            // Narrow (a 360 px window): the Copy button wraps under the address.
            let wrap = ui.available_width() < WRAP_BELOW;
            let row = |ui: &mut Ui| {
                let mut url = p.now.url.clone();
                let w = if wrap { ui.available_width() } else { (ui.available_width() - 150.0 - space::S).max(80.0) };
                let field = ui.add_sized(vec2(w, 28.0), egui::TextEdit::singleline(&mut url));
                out.address = Some(field.rect);
                ui.ctx().accesskit_node_builder(field.id, |node| node.set_label("Public link address"));
                let c = ui.add(secondary_button(look, "Copy public link").painted_icon(super::link_icon));
                out.copy_public = Some(c.rect);
                if c.clicked() {
                    ui.ctx().copy_text(p.now.url.clone());
                }
            };
            if wrap {
                ui.vertical(row);
            } else {
                ui.horizontal(row);
            }
        }
        // Each label stays on its box's line (vertically centred); only a whole label + box pair wraps.
        ui.horizontal_wrapped(|ui| {
            let (l, b) = pair(ui, 52.0, 120.0);
            out.expires_label = Some(label_at(ui, look, l, "Expires"));
            let id = ui.scope_id().with("share_public_expires");
            out.expires = Some(super::text_field_at(ui, look, b, egui::TextEdit::singleline(&mut p.now.expires), id, text::BODY, EXPIRES_HINT).rect);
            ui.add_space(space::S);
            let (l, b) = pair(ui, 66.0, 150.0);
            out.password_label = Some(label_at(ui, look, l, "Password"));
            let hint = if p.start.has_password { "Set: type to change" } else { "None" };
            let id = ui.scope_id().with("share_public_password");
            out.password = Some(super::text_field_at(ui, look, b, egui::TextEdit::singleline(&mut p.password), id, text::BODY, hint).rect);
        });
        if p.start.has_password {
            let r = super::tick_box(ui, look, &mut p.remove_password, "Remove password");
            out.remove_password = Some(r.rect);
        }
        let r = super::tick_box(ui, look, &mut p.now.no_download, "View only: hide download, print and copy");
        out.view_only = Some(r.rect);
    }
}

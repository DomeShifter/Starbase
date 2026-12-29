//! The owner-only extras of the shared Share window (card 159 step B): the Public link (anyone on
//! the internet, expiry, password, view only) for Sheets and Drive files. It sits under General
//! access (inside "Link settings" on a short window). Nothing here talks to the server: the app
//! reads [`ShareDialog::public_change`] when Done sends a [`super::share_dialog::ShareEvent::Save`].

use egui::{Rect, RichText, Ui, vec2};

use super::share_dialog::{Kind, ShareDialog};
use super::{Look, secondary_button, toggle_switch};
use crate::current::{space, text};
use crate::half_written::WindowField;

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
    /// What became of the last Copy public link, and when.
    pub copied: Option<(bool, f64)>,
}

/// Where the extras were drawn, for test hooks.
#[derive(Clone, Debug, Default)]
pub struct ExtrasOut {
    pub public_switch: Option<Rect>,
    /// The amber box: what a public link gives away.
    pub public_warning: Option<(Rect, &'static str)>,
    pub expires: Option<Rect>,
    pub password: Option<Rect>,
    pub remove_password: Option<Rect>,
    pub view_only: Option<Rect>,
    pub copy_public: Option<Rect>,
    /// What the window says about that copy.
    pub copy_says: Option<(&'static str, Rect)>,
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

/// What a public link gives away besides what the page shows: said while the link is on, before Save too.
/// The whole file goes out, so "View only" takes nothing away. "" = this kind has no public link.
/// Drive opens the window for "a file", whatever it is: then the name's ending says which words fit.
pub fn public_warning(kind: Kind, name: &str) -> &'static str {
    use starbase_templates::kinds::{FileKind, kind_of};
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let kind = match (kind, ending.as_str()) {
        // Plain text: no comments, hidden sheets or names in it.
        (Kind::File, "csv") => Kind::File,
        // Office files no app here opens; a link still gives them away whole.
        (Kind::File, "xlsb" | "xltx") => Kind::Sheet,
        (Kind::File, "pptm" | "ppt" | "odp") => Kind::Slides,
        (Kind::File, _) => match kind_of(name) {
            Some(FileKind::Doc | FileKind::Legacy) => Kind::Doc,
            Some(FileKind::Sheet) => Kind::Sheet,
            Some(FileKind::Slides) => Kind::Slides,
            Some(FileKind::Board) | None => Kind::File,
        },
        _ => kind,
    };
    match kind {
        Kind::Doc => {
            "Check the document before you share it. Anyone with the link also gets any comments (resolved ones too), suggested changes and hidden text, with the names and usernames of the people who wrote them and of whoever saved it last. Don't count on \u{201c}View only\u{201d} to hide these. The link always gives the latest version."
        }
        Kind::Sheet => {
            "Check the spreadsheet before you share it. Anyone with the link also gets any comments and notes, with the names and usernames of the people who wrote them, and any hidden sheets, rows and columns. Don't count on \u{201c}View only\u{201d} to hide these. The link always gives the latest version."
        }
        Kind::Slides => {
            "Check the presentation before you share it. Anyone with the link also gets any comments, with the names and usernames of the people who wrote them, the speaker notes and any hidden slides. Don't count on \u{201c}View only\u{201d} to hide these. The link always gives the latest version."
        }
        Kind::File => {
            "Check the file before you share it. Anyone with the link can get the whole file, including details you may not see when you open it, such as where a photo was taken. The link always gives the latest version."
        }
        Kind::Folder | Kind::Album | Kind::Notebook | Kind::Drive => "",
    }
}

/// A 28 px-high box area `w` wide at the cursor.
fn box_area(ui: &mut Ui, w: f32) -> Rect {
    ui.allocate_exact_size(vec2(w, 28.0), egui::Sense::hover()).0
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
        // Only the owner changes the public link: anyone else never sends one (the server refuses it too).
        if !self.may_set_extras() {
            return None;
        }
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
        let kind = self.kind;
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
        ui.add_space(space::S);
        let words = public_warning(kind, &self.name);
        out.public_warning = super::inline_message(ui, look, super::MessageTone::Warning, words).map(|r| (r.rect, words));
        ui.add_space(space::S);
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
                    p.copied = None;
                    crate::copy_out::button(ui.ctx(), "public link", &p.now.url);
                }
            };
            if wrap {
                ui.vertical(row);
            } else {
                ui.horizontal(row);
            }
            let now = ui.input(|i| i.time);
            p.copied = crate::copy_out::answered(ui.ctx(), "public link").map(|ok| (ok, now)).or(p.copied).filter(|(ok, at)| !ok || now - at < 2.0);
            if let Some((ok, _)) = p.copied {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                let words = if ok { "Copied" } else { "Couldn't copy here: select the address above and press Ctrl+C." };
                out.copy_says = Some((words, ui.label(RichText::new(words).size(text::NOTE).color(look.dim)).rect));
            }
        }
        // Each label sits on its own line above its box, left-aligned with it; the two groups wrap as wholes.
        let side_by_side = ui.available_width() >= 120.0 + 150.0 + space::L;
        let mut groups = |ui: &mut Ui| {
            ui.vertical(|ui| {
                ui.set_width(120.0);
                out.expires_label = Some(ui.label(RichText::new("Expires").size(text::BODY).color(look.text)).rect);
                let b = box_area(ui, 120.0);
                let id = ui.scope_id().with("share_public_expires");
                out.expires = Some(super::line_field_at(ui, look, b, &mut WindowField(&mut p.now.expires), id, text::BODY, EXPIRES_HINT).rect);
                ui.label(RichText::new("Format: YYYY-MM-DD").size(text::NOTE).color(look.dim));
            });
            ui.vertical(|ui| {
                ui.set_width(150.0);
                out.password_label = Some(ui.label(RichText::new("Password").size(text::BODY).color(look.text)).rect);
                let b = box_area(ui, 150.0);
                let hint = if p.start.has_password { "Set: type to change" } else { "None" };
                let id = ui.scope_id().with("share_public_password");
                out.password = Some(super::line_field_at(ui, look, b, &mut WindowField(&mut p.password), id, text::BODY, hint).rect);
            });
        };
        if side_by_side {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                groups(ui)
            });
        } else {
            ui.vertical(|ui| groups(ui));
        }
        if p.start.has_password {
            let r = super::tick_box(ui, look, &mut p.remove_password, "Remove password");
            out.remove_password = Some(r.rect);
        }
        let r = super::tick_box(ui, look, &mut p.now.no_download, "View only: hide download, print and copy");
        out.view_only = Some(r.rect);
    }
}

#[path = "share_public_tests.rs"]
#[cfg(test)]
mod tests;

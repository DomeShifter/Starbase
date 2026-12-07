//! The owner-only extras of the shared Share window (card 159 step B): the Public link (anyone on
//! the internet, expiry, password, view only) for Sheets and Drive files, and "Remove location when
//! sharing" for Drive items. Both sit under General access (inside "Link settings" on a short
//! window). Nothing here talks to the server: the app reads [`ShareDialog::public_change`] and
//! [`ShareDialog::keep_location_change`] when Done sends a [`super::share_dialog::ShareEvent::Save`].

use egui::{Rect, RichText, Ui, vec2};

use super::share_dialog::ShareDialog;
use super::{Look, secondary_button, text_field, toggle_switch};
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
    pub location: Option<Rect>,
}

pub const PUBLIC_ON: &str = "On: anyone on the internet with the link can open it";
pub const PUBLIC_OFF: &str = "Off: only people above, signed in here";
pub const LOCATION_SUB: &str = "Photos others download keep no place they were taken";

impl ShareDialog {
    /// The owner-only extras from the server: the public link (`None` = this item has none, e.g. a
    /// folder) and whether locations are kept (`None` = no location setting here).
    pub fn load_extras(&mut self, public: Option<PublicLink>, keep_location: Option<bool>) {
        self.public = public.map(|p| PublicDraft { start: p.clone(), now: p, ..PublicDraft::default() });
        self.location = keep_location.map(|k| (!k, !k));
    }

    /// Only the owner changes the public link and the location setting (server rule).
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

    /// The `keep_location` Done sends, if it changed.
    pub fn keep_location_change(&self) -> Option<bool> {
        self.location.and_then(|(start, now)| (start != now).then_some(!now))
    }

    /// The reverse of the extras about to be saved (for Undo). A password set now is removed; an
    /// old password can't be brought back.
    pub fn extras_undo(&self) -> (Option<PublicSave>, Option<bool>) {
        let public = self.public_change().and(self.public.as_ref()).map(|p| PublicSave {
            on: p.start.on,
            expires: p.start.expires.clone(),
            no_download: p.start.no_download,
            password: (!p.start.has_password && !p.password.is_empty()).then(String::new),
        });
        (public, self.location.and_then(|(start, now)| (start != now).then_some(!start)))
    }

    /// Whether the extras changed (part of [`ShareDialog::has_changes`]).
    pub fn extras_changed(&self) -> bool {
        self.public_change().is_some() || self.keep_location_change().is_some()
    }

    /// The summary words for the extras ("Public link changed").
    pub fn extras_summary(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if self.public_change().is_some() {
            parts.push("Public link changed".to_string());
        }
        if self.keep_location_change().is_some() {
            parts.push("Location setting changed".to_string());
        }
        parts
    }

    /// Draws the extras under General access.
    pub(crate) fn show_extras(&mut self, ui: &mut Ui, look: &Look, out: &mut ExtrasOut) {
        let owner = self.may_set_extras();
        if let Some((_, now)) = self.location.as_mut() {
            ui.add_space(space::S);
            let r = toggle_switch(ui, look, *now, "Remove location when sharing", owner);
            if r.clicked() && owner {
                *now = !*now;
            }
            out.location = Some(r.rect);
            ui.label(RichText::new(LOCATION_SUB).size(text::NOTE).color(look.dim));
        }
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
            ui.label(RichText::new("Press Done to create the link.").size(text::NOTE).color(look.dim));
        } else {
            ui.horizontal(|ui| {
                let mut url = p.now.url.clone();
                let w = (ui.available_width() - 72.0 - space::S).max(80.0);
                let field = ui.add_sized(vec2(w, 28.0), egui::TextEdit::singleline(&mut url));
                ui.ctx().accesskit_node_builder(field.id, |node| node.set_label("Public link address"));
                let c = ui.add(secondary_button(look, "Copy"));
                out.copy_public = Some(c.rect);
                if c.clicked() {
                    ui.ctx().copy_text(p.now.url.clone());
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Expires").size(text::BODY).color(look.text));
            ui.scope(|ui| {
                ui.set_width(120.0);
                out.expires = Some(text_field(ui, look, "share_public_expires", &mut p.now.expires, "Never (YYYY-MM-DD)").rect);
            });
            ui.add_space(space::S);
            ui.label(RichText::new("Password").size(text::BODY).color(look.text));
            let hint = if p.start.has_password { "Set: type to change" } else { "None" };
            out.password = Some(text_field(ui, look, "share_public_password", &mut p.password, hint).rect);
        });
        if p.start.has_password {
            let r = super::tick_box(ui, look, &mut p.remove_password, "Remove password");
            out.remove_password = Some(r.rect);
        }
        let r = super::tick_box(ui, look, &mut p.now.no_download, "View only: hide download, print and copy");
        out.view_only = Some(r.rect);
    }
}

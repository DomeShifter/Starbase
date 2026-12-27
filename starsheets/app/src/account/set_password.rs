//! People (owner): the rarer actions of a person's row, behind its "⋮", and the window that sets a
//! new password for somebody who forgot theirs (card 689). `account/mod.rs` is built for the browser
//! only; this file is built on the build box too (declared in main.rs), so its tests run. It draws,
//! and says what to send; `mod.rs` sends it.

use egui::{RichText, Ui};
use serde_json::{Value as Json, json};

use crate::{house, theme};

/// Where the new password goes: in the body, never in the address.
pub(crate) const URL: &str = "api/users/password";
/// The box's name for the test hook (what is typed in it is never in the hook).
const BOX: &str = "people:new-password";

/// Whether the owner may set a new password for somebody. The server refuses it where it couldn't be
/// used: with single sign-on only (`sso_only`), nobody but owners signs in with a password.
pub(crate) fn may_set(sso_only: bool, me: &str, username: &str, owner: bool) -> bool {
    username != me && (owner || !sso_only)
}

/// What was picked in a row's "⋮" menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    NewPassword,
    Remove,
}

/// The "⋮" of a person's row and its menu; only their room when there is
/// nothing to pick, so the links of all rows stand in line. Remove asks first.
pub(crate) fn more(ui: &mut Ui, username: &str, name: &str, password: bool, remove: bool) -> Option<Pick> {
    if !password && !remove {
        ui.allocate_space(egui::Vec2::splat(starbase_design::ui::ROUND_BUTTON));
        return None;
    }
    let mut pick = None;
    // By the username: the list may be read again while the menu is open.
    ui.push_id(("people-more", username), |ui| {
        let r = starbase_design::ui::more_button(ui, theme::look(), &format!("More options for {}", shown(name, username)));
        house::target(ui.ctx(), &format!("people:more:{username}"), r.rect);
        starbase_design::ui::menu_below(ui, &r, None, |ui| {
            house::menu(ui, 220.0);
            if password && house::menu_row(ui, None, "Set a new password…", "", true) {
                pick = Some(Pick::NewPassword);
            }
            if password && remove {
                house::menu_sep(ui);
            }
            if remove && house::menu_row_danger(ui, None, "Remove…", "", true) {
                pick = Some(Pick::Remove);
            }
            if pick.is_some() {
                ui.close();
            }
        });
    });
    pick
}

/// The question before somebody is removed (it can't be undone).
pub(crate) fn ask_remove(ctx: &egui::Context, username: &str, name: &str) -> starbase_design::ui::Confirm {
    let name = shown(name, username);
    let line = format!("{name} ({username}) can't sign in any more. Their files go to the owner of this server.");
    house::confirm(ctx, "people:remove", &format!("Remove {name}?"), &line, "Remove")
}

fn shown<'a>(name: &'a str, username: &'a str) -> &'a str {
    if name.trim().is_empty() { username } else { name.trim() }
}

/// Whose password it is, and what of theirs a new one changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Who {
    pub username: String,
    pub name: String,
    /// Their single sign-on link, as People shows it ("ann@example.com at Keycloak").
    pub link: Option<String>,
    pub two_step: bool,
}

/// What a new password does (`auth::sign_out_after_password` on the server), for somebody who isn't
/// technical, and only what is so for this person. `apps`: how many desktop apps they connected, if known.
pub(crate) fn what_it_does(who: &Who, apps: Option<usize>) -> String {
    let mut s = format!("{} is signed out on every device and signs in again with the new password.", shown(&who.name, &who.username));
    match apps {
        Some(0) => {}
        Some(_) => s.push_str(" Their desktop apps have to be connected again."),
        None => s.push_str(" Any desktop apps they use have to be connected again."),
    }
    if let Some(link) = &who.link {
        s.push_str(&format!(" Signing in with {link} stops working until they link it again."));
    }
    if who.two_step {
        s.push_str(" They still need a code from their phone too, because two-step sign-in stays on.");
    }
    s.push_str(" Tell them the password yourself: Starbase doesn't send it.");
    s
}

/// The window, while it is open.
#[derive(Default)]
struct Window {
    who: Who,
    apps: Option<usize>,
    typed: String,
    show: bool,
    sending: bool,
    error: Option<String>,
    /// The box has been given the keys (once: every frame would swallow Enter).
    focused: bool,
    /// The box, to clear its undo history when the window closes.
    field: Option<egui::Id>,
}

/// What to send: the number of the opening and the person's name (both come back with the answer), and the body.
pub(crate) struct Request {
    pub opening: u64,
    pub name: String,
    pub body: Json,
}

#[derive(Default)]
pub(crate) struct NewPassword {
    /// Counts the openings: an answer to an earlier one never touches the window open now.
    opening: u64,
    window: Option<Window>,
}

impl NewPassword {
    /// Opens the window for `who`, empty. Returns the number its answers must carry.
    pub(crate) fn open(&mut self, ctx: &egui::Context, who: Who) -> u64 {
        self.close(ctx);
        self.opening += 1;
        self.window = Some(Window { who, ..Window::default() });
        self.opening
    }

    /// Closes the window. The password goes, also from the box's own undo history: Ctrl+Z in the next
    /// person's box would bring it back.
    pub(crate) fn close(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.window.take().and_then(|w| w.field) {
            ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(id));
        }
    }

    /// The list of people was read again: the window says what is so now.
    pub(crate) fn people(&mut self, mut everyone: impl Iterator<Item = Who>) {
        if let Some(w) = &mut self.window
            && let Some(now) = everyone.find(|p| p.username == w.who.username)
        {
            w.who = now;
        }
    }

    /// How many desktop apps they connected (None: it couldn't be read).
    pub(crate) fn apps(&mut self, opening: u64, apps: Option<usize>) {
        if let Some(w) = self.window.as_mut().filter(|_| self.opening == opening) {
            w.apps = apps;
        }
    }

    /// The server answered. Returns what People says about it; None: the window says it (a refusal, and
    /// what was typed stays).
    pub(crate) fn answered(&mut self, ctx: &egui::Context, opening: u64, name: &str, answer: Result<(), String>) -> Option<Result<String, String>> {
        let open = self.opening == opening && self.window.is_some();
        match answer {
            Ok(()) => {
                if open {
                    self.close(ctx);
                }
                Some(Ok(format!("{name} has a new password. Tell them what it is: Starbase doesn't send it.")))
            }
            Err(why) => match self.window.as_mut().filter(|_| open) {
                Some(w) => {
                    (w.sending, w.error, w.focused) = (false, Some(why), false);
                    None
                }
                None => Some(Err(format!("New password for {name}: {why}"))),
            },
        }
    }

    /// Draws the window when it is open; Some: ask the server this.
    pub(crate) fn ui(&mut self, ctx: &egui::Context) -> Option<Request> {
        let w = self.window.as_mut()?;
        let (mut close, mut go) = (false, false);
        house::dialog(ctx, "starsheets_new_password", 400.0, "Set a new password", Some(&mut close), |ui| {
            let room = ui.available_width();
            let who = starbase_design::ui::PersonName::listed(&w.who.name, &w.who.username);
            starbase_design::ui::person_name(ui, theme::look(), who, room);
            house::note(ui, &what_it_does(&w.who, w.apps));
            house::gap(ui);
            let hint = "New password (8 characters or more)";
            let r = if w.show { house::text_box(ui, BOX, &mut w.typed, hint) } else { house::password_box(ui, BOX, &mut w.typed, hint) };
            w.field = Some(r.id);
            if !w.focused {
                r.request_focus();
                w.focused = true;
            }
            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(house::S);
            let show = house::checkbox(ui, &mut w.show, "Show password");
            house::target(ctx, "people:new-password:show", show.rect);
            if let Some(e) = &w.error {
                ui.add(starbase_design::ui::copyable(RichText::new(e).size(house::NOTE).color(house::ERROR)));
            }
            match house::actions_gated(ui, &["Cancel", "Set password"], !w.sending && !w.typed.is_empty()) {
                Some(0) => close = true,
                Some(_) => go = true,
                None => {}
            }
        });
        if close || starbase_design::typing::escape_pressed(ctx) {
            self.close(ctx);
            return None;
        }
        if !go || w.sending || w.typed.is_empty() {
            // Enter took the keys from the box.
            w.focused &= !go;
            return None;
        }
        (w.sending, w.error) = (true, None);
        Some(Request {
            opening: self.opening,
            name: shown(&w.who.name, &w.who.username).to_string(),
            body: json!({ "username": w.who.username, "password": w.typed }),
        })
    }
}

#[cfg(test)]
#[path = "set_password_tests.rs"]
mod tests;

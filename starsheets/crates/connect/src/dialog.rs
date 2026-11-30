//! The one sign-in dialog of the desktop Docs and Slides (File › Connect to a server…, card #90),
//! built from the shared pieces (`starbase_design::ui`) so it matches Sheets' sign-in: the server's address, then the code to
//! check in the browser while the app waits for the person to allow it there (starbase-connect
//! does the sign-in on a thread of its own), then "Connected". Disconnect forgets the token here
//! and removes it on the server, also on a thread.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use egui::RichText;
use starbase_design::ui::{self, Look};

use crate::{Server, Step};

enum Stage {
    /// Typing the address (and why the last try failed).
    Address(Option<String>),
    /// Waiting for the server's code.
    Starting,
    /// The code to check in the browser; `opened`: why the browser couldn't be opened.
    Code { code: String, url: String, opened: Option<String> },
    /// Connected as this person.
    Done(String),
}

/// The dialog, while open.
#[derive(Default)]
pub struct ConnectDialog {
    /// The app's name on the server's "Your devices" list ("Starbase Docs").
    app: &'static str,
    /// What the server's Drive holds for this app ("Documents"), for the "Connected" line.
    things: &'static str,
    stage: Option<Stage>,
    address: String,
    focus: bool,
    signing_in: Option<Receiver<Step>>,
    /// A disconnect on its way: what it says when done.
    disconnecting: Option<Receiver<Result<(), String>>>,
}

impl ConnectDialog {
    /// A closed dialog for the app called `app`, whose server files are `things`.
    pub fn new(app: &'static str, things: &'static str) -> Self {
        Self { app, things, ..Self::default() }
    }

    /// Opens the dialog at the address box.
    pub fn open(&mut self) {
        self.stage = Some(Stage::Address(None));
        self.focus = true;
    }

    /// Disconnects from `server` (a thread: the server is told, which can take a moment).
    pub fn disconnect(&mut self, server: Server) {
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("disconnect".into()).spawn(move || {
            let _ = tx.send(server.disconnect());
        });
        if spawned.is_ok() {
            self.disconnecting = Some(rx);
        }
    }

    /// Each frame. Returns a server just connected to (`Some(Some(…))`), or a disconnect done
    /// (`Some(None)`); `look` is the app's colours; `status` gets what to say in the status line.
    pub fn ui(&mut self, ctx: &egui::Context, look: &Look, status: &mut dyn FnMut(String)) -> Option<Option<Server>> {
        let mut changed = None;
        if let Some(rx) = &self.disconnecting {
            match rx.try_recv() {
                Ok(r) => {
                    status(r.err().unwrap_or_else(|| "Disconnected from the server.".to_string()));
                    self.disconnecting = None;
                    changed = Some(None);
                }
                Err(TryRecvError::Disconnected) => self.disconnecting = None,
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        if let Some(rx) = &self.signing_in {
            loop {
                match rx.try_recv() {
                    Ok(Step::Code { user_code, verify_url, opened }) => {
                        self.stage = Some(Stage::Code { code: user_code, url: verify_url, opened: opened.err() });
                    }
                    Ok(Step::Waiting) => {}
                    Ok(Step::Done(server)) => {
                        self.stage = Some(Stage::Done(server.name()));
                        status(format!("Connected to {} as {}.", server.url, server.name()));
                        changed = Some(Some(server));
                        self.signing_in = None;
                        break;
                    }
                    Ok(Step::Failed(why)) => {
                        self.stage = Some(Stage::Address(Some(why)));
                        self.signing_in = None;
                        break;
                    }
                    Err(TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(250));
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.signing_in = None;
                        break;
                    }
                }
            }
        }
        if self.stage.is_some() {
            self.dialog(ctx, look);
        }
        changed
    }

    fn dialog(&mut self, ctx: &egui::Context, look: &Look) {
        let (mut close, mut start) = (false, false);
        let modal = egui::Modal::new(egui::Id::new("starbase_connect_dialog"))
            .frame(egui::Frame::popup(&ctx.global_style()).fill(look.card).corner_radius(12.0).inner_margin(20.0));
        let shown = modal.show(ctx, |ui| {
            ui.set_width(380.0);
            ui::page_title(ui, look, "Connect to a server");
            ui.add_space(8.0);
            match &self.stage {
                Some(Stage::Address(why)) => {
                    ui.label(RichText::new("The address of your Starbase server, as you open it in the browser.").size(14.0).color(look.dim));
                    ui.add_space(6.0);
                    let r = ui::text_field(ui, look, "connect_address", &mut self.address, "https://files.example.org");
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Server address"));
                    // Asked until it has it (the first frames of a new dialog can't take it yet).
                    if self.focus {
                        r.request_focus();
                        self.focus = !r.has_focus();
                    }
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if self.address.trim().to_lowercase().starts_with("http://") {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("http:// isn't encrypted: it works only for a server on your own network, never one on the internet.")
                                .size(13.0)
                                .color(look.dim),
                        );
                    }
                    if let Some(why) = why {
                        ui.add_space(6.0);
                        ui.label(RichText::new(why).size(13.0).color(look.danger));
                    }
                    ui.add_space(10.0);
                    let can = !self.address.trim().is_empty();
                    let r = ui::dialog_footer(ui, look, &["Cancel", "Sign in"], can);
                    close = r[0].clicked();
                    start = (enter || r[1].clicked()) && can;
                }
                Some(Stage::Starting) => {
                    ui.label(RichText::new("Asking the server…").size(14.0).color(look.dim));
                    ui.add_space(10.0);
                    close = ui::dialog_footer(ui, look, &["Cancel"], true)[0].clicked();
                }
                Some(Stage::Code { code, url, opened }) => {
                    let text = match opened {
                        None => format!("We opened your browser. Sign in there if it asks, type this code, and allow {}.", self.app),
                        Some(_) => format!("Open this address in your browser, sign in if it asks, type this code, and allow {}.", self.app),
                    };
                    ui.label(RichText::new(text).size(14.0).color(look.dim));
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| ui.label(RichText::new(code.as_str()).size(30.0).monospace().color(look.text)));
                    if opened.is_some() {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(RichText::new(url.as_str()).size(13.0).color(look.accent)).selectable(true));
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("Waiting for you to allow it…").size(13.0).color(look.dim));
                    ui.add_space(10.0);
                    close = ui::dialog_footer(ui, look, &["Cancel"], true)[0].clicked();
                }
                Some(Stage::Done(name)) => {
                    ui.label(
                        RichText::new(format!("Connected as {name}. {} from the server's Drive now open here.", self.things))
                            .size(14.0)
                            .color(look.dim),
                    );
                    ui.add_space(10.0);
                    close = ui::dialog_footer(ui, look, &["Done"], true)[0].clicked();
                }
                None => {}
            }
        });
        if shown.should_close() {
            close = true;
        }
        if start {
            self.signing_in = Some(crate::connect(&self.address, self.app));
            self.stage = Some(Stage::Starting);
        }
        if close {
            // Dropping the receiver stops the sign-in thread at its next check.
            self.signing_in = None;
            self.stage = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn harness(app: &'static str, things: &'static str) -> Harness<'static, ConnectDialog> {
        let mut dialog = ConnectDialog::new(app, things);
        dialog.open();
        Harness::new_ui_state(
            |ui, d: &mut ConnectDialog| {
                d.ui(ui.ctx(), &Look::pick(false), &mut |_| {});
            },
            dialog,
        )
    }

    #[test]
    fn address_screen_has_one_sign_in_button_and_cancel() {
        for (app, things) in [("Starbase Docs", "Documents"), ("Starbase Slides", "Presentations")] {
            let mut h = harness(app, things);
            h.run();
            h.get_by_label("Connect to a server");
            h.get_by_label("Server address");
            h.get_by_label("Sign in");
            h.get_by_label("Cancel");
            assert!(h.query_by_label("Connect").is_none(), "no second main button");
        }
    }

    #[test]
    fn cancel_closes_it() {
        let mut h = harness("Starbase Docs", "Documents");
        h.run();
        h.get_by_label("Cancel").click();
        h.run();
        assert!(h.query_by_label("Connect to a server").is_none());
    }

    #[test]
    fn a_failed_try_shows_its_message() {
        let mut h = harness("Starbase Slides", "Presentations");
        h.state_mut().stage = Some(Stage::Address(Some("Wrong password.".into())));
        h.run();
        h.get_by_label("Wrong password.");
    }

    #[test]
    fn code_and_done_screens_name_the_app() {
        let mut h = harness("Starbase Slides", "Presentations");
        h.state_mut().stage = Some(Stage::Code { code: "ABCD-1234".into(), url: "https://x".into(), opened: None });
        h.run();
        h.get_by_label_contains("allow Starbase Slides");
        h.get_by_label("ABCD-1234");
        h.state_mut().stage = Some(Stage::Done("Sam".into()));
        h.run();
        h.get_by_label_contains("Presentations from the server's Drive");
        h.get_by_label("Done");
    }
}

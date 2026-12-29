//! Card 177 B4: a file inside a folder that is being moved. The editor shows the shared band
//! ("This file is being moved…") under its toolbar and is read-only until the move ends. The flag
//! is the server's `moving` in the file's sharing reply; it is read once when the file opens and,
//! only while a move is showing, again every 10 seconds (no polling otherwise).

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::{cell::RefCell, rc::Rc};

#[cfg(target_arch = "wasm32")]
use crate::files::{Method, enc, fetch};
#[cfg(target_arch = "wasm32")]
use starbase_design::browser_file::tells_role;

/// How often a shown move is asked about again.
#[cfg(target_arch = "wasm32")]
const ASK_EVERY_S: f64 = 10.0;

#[derive(Default)]
pub struct Watch {
    moving: bool,
    started: bool,
    asked_at: f64,
    inflight: bool,
    inbox: Rc<RefCell<Option<Option<bool>>>>,
    /// Card 303 8c: once `api/drives` has answered for a drive's file, the read-only text naming
    /// the drive. Empty until then: plain "View only".
    reason: Rc<RefCell<Option<String>>>,
    /// Card 303: what the server last said this person may do (None: not yet told).
    last_can_edit: Option<bool>,
    /// Set when the person was demoted while the file is open: the next tick reads the file's
    /// sharing reply and the drives list again, so the reason names the drive.
    reread: bool,
}

/// The id of the drive a file is in, from its sharing reply (None: not in a drive).
pub fn drive_of(sharing: &serde_json::Value) -> Option<String> {
    starbase_design::drive_reason::drive_id(sharing)
}

impl Watch {
    /// Whether the file's folder is being moved now (the tests set it by hand).
    #[cfg(test)]
    pub fn set(&mut self, on: bool) {
        self.moving = on;
    }

    /// The read-only text with the drive named ("View only: you are a Viewer in Team"), when the
    /// server has said which drive the file is in; else None (the caller says plain "View only").
    pub fn reason(&self) -> Option<String> {
        self.reason.borrow().clone()
    }

    /// Takes in the first sharing reply and, for a drive's file, the drives list (the tests call
    /// it with real replies; the browser fetches the list after the first reply).
    #[cfg(test)]
    pub fn learn(&mut self, sharing: &serde_json::Value, drives: Option<&serde_json::Value>) {
        *self.reason.borrow_mut() = drive_of(sharing).map(|_| starbase_design::drive_reason::reason(sharing, drives));
    }

    /// Card 303: say what the server's Welcome allows this person. Going from editing to view only
    /// asks for a fresh read of the reason (the first read, as an Editor, has none); going back to
    /// editing clears it. Returns whether a re-read is wanted now.
    pub fn access(&mut self, can_edit: bool) -> bool {
        let demoted = self.last_can_edit == Some(true) && !can_edit;
        self.last_can_edit = Some(can_edit);
        if can_edit {
            *self.reason.borrow_mut() = None;
            self.reread = false;
        } else if demoted {
            self.reread = true;
        }
        self.reread
    }

    /// Whether the file's folder is being moved now.
    pub fn on(&self) -> bool {
        self.moving
    }

    /// Takes in an answer, and asks (once when the file opens, then every 10 s while a move is shown).
    #[cfg(target_arch = "wasm32")]
    pub fn tick(&mut self, ctx: &egui::Context, id: &str) {
        if let Some(answer) = self.inbox.borrow_mut().take() {
            self.inflight = false;
            self.moving = answer.unwrap_or(self.moving);
        }
        let now = ctx.input(|i| i.time);
        if !self.inflight && !id.is_empty() && (!self.started || self.reread || (self.moving && now - self.asked_at >= ASK_EVERY_S)) {
            let first = !self.started || self.reread;
            self.started = true;
            self.reread = false;
            self.asked_at = now;
            self.inflight = true;
            let (inbox, ctx, url, reason) = (self.inbox.clone(), ctx.clone(), format!("api/files/{}/sharing", enc(id)), self.reason.clone());
            wasm_bindgen_futures::spawn_local(async move {
                // A failed read changes nothing: the last answer stays.
                let answer = match fetch(Method::Get, &url, None, None).await {
                    Ok((200, _, body)) => serde_json::from_slice::<serde_json::Value>(&body).ok().map(|v| {
                        if first && drive_of(&v).is_some() {
                            drive_reason(v.clone(), reason.clone(), ctx.clone());
                        }
                        v["moving"].as_bool().unwrap_or(false)
                    }),
                    _ => None,
                };
                *inbox.borrow_mut() = Some(answer);
                ctx.request_repaint();
            });
        }
        if self.moving {
            ctx.request_repaint_after(std::time::Duration::from_secs(ASK_EVERY_S as u64));
        }
    }
}

/// Asks whether this person can open the file; `None`: no telling (no network, somebody else signed in,
/// a page that is not the server's).
#[cfg(target_arch = "wasm32")]
pub fn ask_whether_there(ctx: &egui::Context, id: &str, out: Rc<RefCell<Option<Option<bool>>>>) {
    let (ctx, url) = (ctx.clone(), format!("api/files/{}/sharing", enc(id)));
    wasm_bindgen_futures::spawn_local(async move {
        let there = match fetch(Method::Get, &url, None, None).await {
            Ok((_, headers, _)) if starbase_design::page_person::answered_other(&headers) => None,
            Ok((200, _, body)) => tells_role(200, &body).then_some(true),
            Ok((403 | 404, ..)) => Some(false),
            _ => None,
        };
        *out.borrow_mut() = Some(there);
        ctx.request_repaint();
    });
}

/// Asks for the drives list and stores the read-only text naming this file's drive. A failed
/// read leaves the text unset: the plain "View only" stays (the file is read-only either way).
#[cfg(target_arch = "wasm32")]
fn drive_reason(sharing: serde_json::Value, out: Rc<RefCell<Option<String>>>, ctx: egui::Context) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Ok((200, _, body)) = fetch(Method::Get, "api/drives", None, None).await
            && let Ok(drives) = serde_json::from_slice::<serde_json::Value>(&body)
        {
            *out.borrow_mut() = Some(starbase_design::drive_reason::reason(&sharing, Some(&drives)));
            ctx.request_repaint();
        }
    });
}

/// Whether the editor is read-only: the person may not edit, or the file is being moved.
pub fn read_only(can_edit: bool, moving: bool) -> bool {
    !can_edit || moving
}

/// Where the toolbar ends, for the band (say it once a frame after the toolbar is drawn).
pub fn set_head_bottom(ctx: &egui::Context, bottom: f32) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("sheets_head_bottom"), bottom));
}

/// The shared band under the toolbar while a move is shown.
pub fn band(ctx: &egui::Context, moving: bool) {
    let top = ctx.data(|d| d.get_temp::<f32>(egui::Id::unique("sheets_head_bottom"))).unwrap_or(96.0);
    starbase_design::ui::message_bar::moving_bar(ctx, crate::theme::look(), moving, top);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    /// Card 177 B4, Kanban: a board's page (`home/kanban.rs`, browser-only, so not buildable here)
    /// decides with `read_only` and draws the band with `band` under its top bar; this runs both the
    /// way it does: the band shows while moving, editing is blocked, and both clear when it ends.
    #[test]
    fn a_board_in_a_moving_folder_shows_the_band_and_cannot_be_changed() {
        const BAND: &str = "This file is being moved. Changes are paused until the move ends.";
        let mut h = Harness::builder().with_size(egui::vec2(1280.0, 700.0)).build_ui_state(
            |ui, watch: &mut Watch| {
                set_head_bottom(ui.ctx(), 64.0);
                band(ui.ctx(), watch.on());
            },
            Watch::default(),
        );
        h.run();
        assert!(h.query_by_label(BAND).is_none(), "no band normally");
        assert!(!read_only(true, h.state().on()), "editable normally");
        assert!(read_only(false, false), "a viewer stays read-only");
        h.state_mut().set(true);
        h.run_steps(3);
        assert!(h.query_by_label(BAND).is_some(), "the band shows");
        assert!(read_only(true, h.state().on()), "editing is blocked");
        h.state_mut().set(false);
        h.run_steps(3);
        assert!(h.query_by_label(BAND).is_none(), "the band goes");
        assert!(!read_only(true, h.state().on()), "editing is back");
    }
}

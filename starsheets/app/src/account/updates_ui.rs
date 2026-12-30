//! "New versions" in Settings (card 713): what the section asks the server for and where its answers go.
//! Browser only, like `account/mod.rs`; the section itself is in `updates.rs`.

use egui::Ui;
use serde_json::json;

use super::{Account, call_timed, me};
use crate::account_updates::{Act, Reply};
use crate::files::{Method, fetch_with_timeout};

/// How long the server may take: for Look now it waits for GitHub itself (10 seconds at most).
const WAIT_MS: i32 = 30_000;

impl From<Reply> for super::Reply {
    fn from(r: Reply) -> Self {
        super::Reply::Updates(r)
    }
}

impl Account {
    /// Only an owner is told, and only on a server with accounts.
    fn told_of_updates(&self) -> bool {
        self.auth && me().is_some_and(|m| m.owner)
    }

    pub(super) fn ask_updates(&self, ctx: &egui::Context) {
        if !self.told_of_updates() {
            return;
        }
        let asked = self.updates.changes;
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let r = match fetch_with_timeout(Method::Get, "api/updates", None, None, Some(WAIT_MS)).await {
                Ok((200, _, body)) => serde_json::from_slice(&body).map_or(Reply::StateFailed(asked), |v| Reply::State(asked, v)),
                Ok((403, ..)) => Reply::NotOwner(asked),
                _ => Reply::StateFailed(asked),
            };
            inbox.borrow_mut().push(r.into());
            ctx.request_repaint();
        });
    }

    pub(super) fn take_updates_reply(&mut self, ctx: &egui::Context, r: Reply) {
        if self.updates.take(r) {
            self.ask_updates(ctx);
        }
    }

    /// The section at the end of the first tab. It works at once: the window's Save has no part in it.
    pub(super) fn updates_ui(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        if self.updates.waits() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if self.updates.poll(ctx.input(|i| i.time)) {
                self.ask_updates(ctx);
            }
        }
        let Some(act) = self.updates.ui(ui, self.told_of_updates()) else { return };
        self.updates.sends(act);
        let (url, body) = match act {
            Act::Switch(on) => ("api/updates", json!({ "on": on })),
            Act::Look => ("api/updates/look", json!({})),
        };
        let (then, failed) = (|v| Reply::Sent(v).into(), |e| Reply::SendFailed(e).into());
        call_timed(&self.inbox, ctx, Method::Post, url, Some(body), None, Some(WAIT_MS), then, failed);
    }
}

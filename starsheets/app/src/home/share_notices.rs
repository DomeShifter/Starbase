//! Card 355 S6: the "Ada shared Budget.xlsx with you" notice in Drive, Photos and Notes. The words,
//! the one-at-a-time rule and the buttons are the design crate's `share_notice`; this file asks the
//! server, sends the DELETE and opens the item. Fetched with the drives list (never faster).

use super::*;
use starbase_design::ui::share_notice::{self as sn, Action, Notice};

impl Home {
    /// `GET api/share-notices`. A failed GET (no route, no answer) shows nothing and clears nothing.
    pub(super) fn load_share_notices(&self, ctx: &egui::Context) {
        if !self.accounts {
            return;
        }
        call_any(&self.store, &self.inbox, ctx, Method::Get, sn::ROUTE.into(), None, |r| match r {
            Ok(b) => Reply::ShareNotices(Some(sn::parse(&serde_json::from_slice::<Json>(&b).unwrap_or_default()))),
            Err(_) => Reply::ShareNotices(None),
        });
    }

    pub(super) fn share_notices_arrived(&mut self, ctx: &egui::Context, list: Option<Vec<Notice>>) {
        if let Some(list) = list {
            self.drv.share_notices.arrived(ctx, list);
            self.share_notice_waits(ctx);
        }
    }

    /// Every frame, after the message bar was drawn: a click on the notice sends ONE DELETE for
    /// that item and key, and Open then opens the item.
    pub(super) fn share_notice_ui(&mut self, ctx: &egui::Context) {
        if self.share_notice_waits(ctx) {
            return;
        }
        let action = self.drv.share_notices.ui(ctx);
        if let Some(action) = action {
            self.share_notice_acted(ctx, action);
        }
    }

    /// Whether Drive or Photos shows a message of its own ("... moved to bin   Undo", a failed move's "Try again"). It has
    /// the place of the notices (this one, and "added you to the shared drive"), which wait until it has gone.
    pub(super) fn own_message(&self, ctx: &egui::Context) -> bool {
        let own = self.undo.note.is_some() || self.big.message.is_some() || starbase_design::ui::message_bar::own_showing(ctx);
        if own {
            // Look again when it may have gone; not every frame.
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        own
    }

    fn share_notice_waits(&mut self, ctx: &egui::Context) -> bool {
        let waits = self.own_message(ctx);
        if waits {
            self.drv.share_notices.wait(ctx);
        }
        waits
    }

    /// What a click does: ONE DELETE for that item and key; Open then opens the item.
    pub(super) fn share_notice_acted(&mut self, ctx: &egui::Context, action: Action) {
        let n = action.notice().clone();
        let sent = n.clone();
        call_any(&self.store, &self.inbox, ctx, Method::Delete, sn::ROUTE.into(), Some(sn::delete_body(&n)), move |r| {
            Reply::ShareNoticeCleared(sent, r.is_ok())
        });
        if matches!(action, Action::Open(_)) {
            self.open_share_notice_item(ctx, &n);
        }
    }

    /// Open: a file in its app, a folder in Drive, a notebook in Notes, an album in Photos.
    fn open_share_notice_item(&mut self, ctx: &egui::Context, n: &Notice) {
        match n.item.as_str() {
            "file" => self.activate_file(ctx, &n.key, &n.name),
            "folder" => self.go_folder(&format!("~{}/{}", n.key, n.name)),
            #[cfg(target_arch = "wasm32")]
            "notebook" => super::items::open_in_new_tab("notes", &n.key),
            "album" => self.open_album_notice(ctx, &n.key),
            _ => {}
        }
    }

    /// An album notice: into Photos' Albums page, and the album opens when the list arrives (the
    /// same path as a copied album link, `?album=OWNER/ID`).
    fn open_album_notice(&mut self, ctx: &egui::Context, key: &str) {
        let Some(root) = self.photos_root().map(str::to_string).filter(|_| key.contains('/')) else { return };
        #[cfg(target_arch = "wasm32")]
        {
            let _ = root;
            self.switch_workspace_url(ctx, header::Workspace::Photos, true);
        }
        // Without a browser address to write: the same state switch_workspace_url sets for Photos.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = ctx;
            self.photos.set_on(&self.store, true);
            self.photo_nav = Default::default();
            self.photo_nav.photos_folder = Some(root);
            self.photos.open_library();
        }
        self.photos.open_album_when_listed(key);
    }
}

#[path = "share_notices_tests.rs"]
#[cfg(test)]
mod tests;

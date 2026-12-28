//! Photos > Upload: pictures and videos from this device (on a phone the browser offers the camera
//! roll and the camera) saved into the folder shown. Two at a time; the overall bar and the
//! lines are the shared `UploadBatch` (home/upload_batch.rs, also Drive's); a file already in the folder
//! with exactly the same bytes is reported as a duplicate and not saved again (the server's
//! `skip_dup=1`, crates/server/src/store.rs).

use std::cell::RefCell;
use std::rc::Rc;

use egui::Ui;
#[cfg(any(test, target_arch = "wasm32"))]
use serde_json::{Value as Json, json};

use super::{Got, PhotoMode};
use crate::home::upload_batch::UploadBatch;
use crate::store::{Backend, PickedFile};

type Picked = (Option<String>, Vec<PickedFile>);

#[derive(Default)]
pub(in crate::home) struct Uploads {
    pub batch: UploadBatch,
    /// Files just picked, not taken up yet: the folder they go to (`None`: picked at Resume).
    picked: Rc<RefCell<Vec<Picked>>>,
    /// Where the "+ New" button (whose menu has Upload photos) was drawn (centre, test hook).
    // Only the web test hook reads it.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub btn: Option<[f32; 2]>,
}

impl Uploads {
    /// Files that only this page holds: starting it again would lose them.
    pub fn holds_files(&self) -> bool {
        self.batch.holds_files() || !self.picked.borrow().is_empty()
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let mut v = self.batch.test_state();
        v["button"] = json!(self.btn);
        v
    }
}

impl PhotoMode {
    /// Opens the device's picker (pictures and videos). They go to `folder`, else the folder shown
    /// now: the bytes come later, and another one may be open by then (card 675).
    pub(in crate::home) fn upload_pick(&self, ctx: &egui::Context, store: &Backend, folder: Option<String>) {
        self.pick(ctx, store, Some(folder.or_else(|| self.folder.clone()).unwrap_or_default()));
    }

    fn pick(&self, ctx: &egui::Context, store: &Backend, to: Option<String>) {
        let (picked, ctx) = (self.up.picked.clone(), ctx.clone());
        store.pick_media(Box::new(move |files| {
            picked.borrow_mut().push((to.clone(), files));
            ctx.request_repaint();
        }));
    }

    /// Files picked or dropped for `to` (`None`: picked at Resume, each goes to its upload's own
    /// folder). They are on the bar at once, before any of them is read.
    pub(in crate::home) fn upload_take(&mut self, ctx: &egui::Context, to: Option<&str>, files: Vec<PickedFile>) {
        for file in files {
            let id = match to {
                Some(folder) => self.up.batch.expect(folder, &file.name, &file.name, file.size, file.modified, true),
                None => self.up.batch.expect_resumed(&file.name, file.size, file.modified, true),
            };
            let Some(id) = id else { continue };
            let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
            file.read(Box::new(move |bytes| PhotoMode::push(&inbox, &ctx, Got::Read(id, bytes))));
        }
    }

    /// Paste: the pictures on the computer's clipboard (`from_key`: the Ctrl+V paste event's).
    /// The answer comes back as `Got::OsPaste`, also when there is nothing (never silent), with the
    /// `folder` it was asked in: another one may be open by then.
    pub(in crate::home) fn paste_os_pictures(&self, ctx: &egui::Context, store: &Backend, from_key: bool, folder: String) {
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        store.paste_pictures(from_key, Box::new(move |got| PhotoMode::push(&inbox, &ctx, Got::OsPaste(folder, got))));
    }

    /// A file whose bytes are here: line it up.
    pub(in crate::home) fn upload_add(&mut self, folder: &str, name: String, bytes: Vec<u8>, modified: u64) {
        self.up.batch.add(folder, name, bytes, modified, true);
    }

    /// One answer for file `id`.
    pub(super) fn upload_answer(&mut self, id: usize, r: crate::store::Answer, now: f64) {
        self.up.batch.answer(id, r, now);
    }

    /// Starts what can start; asks for the grid again when the line is empty.
    pub(super) fn upload_pump(&mut self, ctx: &egui::Context, store: &Backend, folder: Option<&str>, now: f64) {
        let picked = std::mem::take(&mut *self.up.picked.borrow_mut());
        for (to, files) in picked {
            self.upload_take(ctx, to.as_deref(), files);
        }
        let (inbox, c2) = (self.inbox.clone(), ctx.clone());
        self.up.batch.pump(ctx, store, now, move |id, r| PhotoMode::push(&inbox, &c2, Got::Uploaded(id, r)));
        // Resume after a reload: the same files picked again carry on from the server's offset.
        if self.up.batch.take_want_pick() {
            self.pick(ctx, store, None);
        }
        if self.up.batch.take_saved() {
            // The new pictures reach the index a moment after the upload answers (the first listing
            // can still say 0 waiting): keep listing for a while, as after a paste.
            self.relist_until = now + super::PASTE_RELIST_FOR;
            if let Some(f) = folder {
                self.list(ctx, store, f);
            }
        }
    }

    /// The bar under the top bar: the shared one.
    pub(super) fn upload_ui(&mut self, ui: &mut Ui) {
        self.up.batch.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use egui_kittest::kittest::Queryable;

    /// Photos draws the same bar as Drive: its counts, bytes and Cancel come from the shared batch.
    #[test]
    fn photos_shows_the_shared_bar() {
        let mut p = PhotoMode::default();
        p.upload_add("ann/Trip", "a.jpg".into(), vec![0; 2048], 0);
        p.upload_add("ann/Trip", "b.jpg".into(), vec![0; 2048], 0);
        let first = p.up.batch.next_to_send(0.0);
        let first = first.iter().find(|s| s.url.starts_with("api/files?")).unwrap();
        p.upload_answer(first.id, Ok((201, br#"{"id":"f1"}"#.to_vec())), 0.0);
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, p: &mut PhotoMode| p.upload_ui(ui), p);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run();
        h.get_by_label("Uploading 1 of 2");
        h.get_by_label("2.0 KB of 4.0 KB");
        h.get_by_label("Trip/b.jpg");
        h.get_by_label("Cancel");
    }
}

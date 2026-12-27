//! Files picked for an upload or dropped on the home screen. A file goes to the folder that was open
//! at the pick or the drop: its bytes arrive later, and another folder may be open by then (card 675).

use super::*;
use crate::store::PickedFile;

/// Where a dropped file goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DropTo {
    /// A folder of the Photos grid (on Photos' own upload bar).
    Photos(String),
    /// A Drive folder.
    Drive(String),
    /// Nowhere: why, in plain words.
    Nowhere(String),
}

impl Home {
    /// The place a file dropped now goes to.
    pub fn drop_target(&self) -> DropTo {
        if self.photos.alb.tab.folder_grid()
            && let Some(folder) = self.photo_folder()
        {
            return DropTo::Photos(folder);
        }
        if self.view_only() || self.view_only_here() {
            return DropTo::Nowhere(VIEW_ONLY.into());
        }
        match self.view.as_ref() {
            // The folder on screen, also while my rights in it are not known yet: then the server
            // decides, and its refusal shows. Never My files instead.
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Drive(_, p)) => DropTo::Drive(p.clone()),
            Some(View::Everyone(p)) if !p.is_empty() => DropTo::Drive(p.clone()),
            // No folder on screen (Recent, Starred, ...): My files, as the Upload menu does.
            _ => self.mine_root().map_or_else(|| DropTo::Nowhere("My files is unavailable.".into()), |p| DropTo::Drive(p.to_string())),
        }
    }

    /// Files picked or dropped for `to`: each is saved there under its own name, any type (`as_is`:
    /// photo.jpg stays photo.jpg), or named on the upload bar with the reason why not.
    /// They are on the bar at once, before any of them is read.
    pub fn take_files(&mut self, ctx: &egui::Context, to: DropTo, files: Vec<PickedFile>) {
        match to {
            DropTo::Photos(folder) => self.photos.upload_take(ctx, Some(&folder), files),
            DropTo::Drive(folder) => {
                for file in files {
                    if let Some(id) = self.uploads.expect(&folder, &file.name, &file.name, file.size, file.modified, false) {
                        self.read_file(ctx, id, file);
                    }
                }
            }
            DropTo::Nowhere(why) => self.error = Some(why),
        }
        ctx.request_repaint();
    }

    /// Files picked at Resume: each goes on in its upload's own folder.
    pub(super) fn take_resumed(&mut self, ctx: &egui::Context, files: Vec<PickedFile>) {
        for file in files {
            if let Some(id) = self.uploads.expect_resumed(&file.name, file.size, file.modified, false) {
                self.read_file(ctx, id, file);
            }
        }
    }

    /// Files were just picked and not taken up yet (they wait for the next frame).
    pub(super) fn just_picked(&self) -> bool {
        self.inbox.borrow().iter().any(|r| matches!(r, Reply::Picked(..) | Reply::PickedFolder(..) | Reply::Resumed(_)))
    }

    /// A file for the folder shown now.
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
    pub fn upload(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, modified: u64) {
        match self.drop_target() {
            DropTo::Photos(folder) => self.photos.upload_add(&folder, name, bytes, modified),
            DropTo::Drive(folder) => self.uploads.add(&folder, name, bytes, modified, false),
            DropTo::Nowhere(why) => self.error = Some(why),
        }
        ctx.request_repaint();
    }
}

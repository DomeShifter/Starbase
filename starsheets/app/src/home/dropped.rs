//! Files dropped on the home screen (uploads). A dropped file carries the folder that was open at
//! the moment of the drop: its bytes arrive later, and another folder may be open by then (card 675).

use super::*;
use crate::store::FileRead;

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

/// One dropped file: where to, name, bytes, last-modified time (ms; 0 = unknown). The date goes
/// with the bytes (card 193 S4 data review 3), never to a later file.
pub(crate) struct Dropped {
    pub to: DropTo,
    pub name: String,
    pub bytes: FileRead,
    pub modified: u64,
}

/// Files dropped on the window for the home screen, taken by [`Home::take_drop`].
pub(crate) type Drops = std::sync::Arc<std::sync::Mutex<Vec<Dropped>>>;

impl Home {
    /// The place a file dropped now goes to.
    pub fn drop_target(&self) -> DropTo {
        if self.photos.alb.tab.folder_grid()
            && let Some(folder) = self.photo_folder()
        {
            return DropTo::Photos(folder);
        }
        if self.view_only_here() {
            return DropTo::Nowhere(VIEW_ONLY.into());
        }
        match self.here().or_else(|| self.mine_root().map(str::to_string)) {
            Some(folder) => DropTo::Drive(folder),
            None => DropTo::Nowhere("My files is unavailable.".into()),
        }
    }

    /// A dropped file's bytes are here: saved under its own name, any type (`as_is`: photo.jpg stays photo.jpg).
    pub fn take_drop(&mut self, ctx: &egui::Context, file: Dropped) {
        let Some(bytes) = file.bytes else { return };
        match self.drop_target() {
            DropTo::Photos(folder) => self.photos.upload_add(&folder, file.name, bytes, file.modified),
            DropTo::Drive(folder) => self.uploads.add(&folder, file.name, bytes, file.modified, false),
            DropTo::Nowhere(why) => self.error = Some(why),
        }
        ctx.request_repaint();
    }

    /// A file for the folder shown now.
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
    pub fn upload(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, modified: u64) {
        let to = self.drop_target();
        self.take_drop(ctx, Dropped { to, name, bytes: Some(bytes), modified });
    }
}

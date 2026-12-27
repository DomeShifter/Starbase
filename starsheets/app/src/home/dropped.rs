//! Files picked for an upload or dropped on the home screen. A file goes to the folder that was open
//! at the pick or the drop: its bytes arrive later, and another folder may be open by then (card 675).

use super::upload_batch::UNREAD;
use super::*;
use crate::store::{FileRead, PickedFile};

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
    pub fn take_files(&mut self, ctx: &egui::Context, to: DropTo, files: Vec<PickedFile>) {
        for file in files {
            let (inbox, ctx, to, name, modified) = (self.inbox.clone(), ctx.clone(), to.clone(), file.name.clone(), file.modified);
            file.read(Box::new(move |bytes| {
                inbox.borrow_mut().push(Reply::Taken(to, name, bytes, modified));
                ctx.request_repaint();
            }));
        }
    }

    pub(super) fn taken(&mut self, ctx: &egui::Context, to: DropTo, name: String, bytes: FileRead, modified: u64) {
        match (to, bytes) {
            (DropTo::Photos(folder), Some(bytes)) => self.photos.upload_add(&folder, name, bytes, modified),
            (DropTo::Photos(_), None) => self.photos.up.batch.leave_out(name, UNREAD.into()),
            (DropTo::Drive(folder), Some(bytes)) => self.uploads.add(&folder, name, bytes, modified, false),
            (DropTo::Drive(_), None) => self.uploads.leave_out(name, UNREAD.into()),
            (DropTo::Nowhere(why), _) => self.error = Some(why),
        }
        ctx.request_repaint();
    }

    /// "Upload folder": the files of a picked folder, for the folder `base`.
    pub(super) fn take_folder(&mut self, ctx: &egui::Context, base: &str, files: Vec<PickedFile>) {
        type Read = Rc<RefCell<crate::store::PickedFolder>>;
        fn next(mut rest: std::vec::IntoIter<PickedFile>, all: Read, done: Box<dyn FnOnce(crate::store::PickedFolder)>) {
            let Some(file) = rest.next() else { return done(std::mem::take(&mut *all.borrow_mut())) };
            let (name, modified) = (file.name.clone(), file.modified);
            file.read(Box::new(move |bytes| {
                all.borrow_mut().push((name, bytes, modified));
                next(rest, all, done);
            }));
        }
        let (store, inbox, ctx, base) = (self.store.clone(), self.inbox.clone(), ctx.clone(), base.to_string());
        next(files.into_iter(), Read::default(), Box::new(move |all| folder_upload::start(store, inbox, ctx, base, all)));
    }

    /// A file for the folder shown now.
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
    pub fn upload(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, modified: u64) {
        let to = self.drop_target();
        self.taken(ctx, to, name, Some(bytes), modified);
    }
}

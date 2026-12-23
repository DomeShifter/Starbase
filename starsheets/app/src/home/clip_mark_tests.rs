//! Card 484: when the computer's clipboard refuses a copy of files, only a Photos folder says so: there Ctrl+V
//! takes a picture from that clipboard first. In Drive Ctrl+V pastes the files all the same.
use super::*;
use crate::store::{Done, Store};
use starbase_design::copy_out::Taken;
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    refused: RefCell<Vec<Option<Taken>>>,
}

impl Store for Fake {
    fn call(&self, _: &egui::Context, _: Method, _: &str, _: Option<Vec<u8>>, _: Done) {}
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn open_here(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn has_photos(&self) -> bool {
        true
    }
    fn clip_mark(&self, _: &egui::Context, _: &str, refused: Option<Taken>) {
        self.refused.borrow_mut().push(refused);
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

#[test]
fn card484_only_a_photos_folder_says_that_a_copy_of_files_was_refused() {
    let fake = Rc::new(Fake::default());
    let mut home = Home::with_store(Backend(fake.clone()));
    home.photo_library = Some(Some("me".into()));
    home.view = Some(View::Mine("me".into()));
    let ctx = egui::Context::default();
    let mut said = |home: &mut Home| {
        for cut in [false, true] {
            home.set_clipboard(&ctx, vec![Item::File("m1".into())], cut);
        }
        fake.refused.take()
    };
    assert_eq!(home.photo_folder(), None);
    assert_eq!(said(&mut home), [None, None], "in Drive the paste works");
    home.photos.on = true;
    assert!(home.photo_folder().is_some());
    assert_eq!(said(&mut home), [Some(Taken::Copy), Some(Taken::CutLater)]);
}

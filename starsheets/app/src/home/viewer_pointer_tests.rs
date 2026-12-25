//! Card 578: a picture's details can be copied, a folder's name is a link, headings show the arrow.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use crate::pointer_check::{over, pointer_check};

#[test]
fn s578_a_pictures_details_can_be_copied_and_only_links_show_a_hand() {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 1600.0)).build_ui(|ui| {
        let mut p = super::super::photos::Pic { id: "p1".into(), name: "IMG_1.jpg".into(), width: 40, height: 30, size: 5000, ..Default::default() };
        p.taken = Some("2024-12-20T14:32:00".into());
        let d = json!({"writable": false, "folder": "ann/Trip", "exif": {"model": "Pixel 8"}, "info": {"title": "At the lake", "caption": ""}});
        house::view_bar_style(ui);
        info_panel(ui, &p, &[], false, &InfoPeople::OutsideLibrary, &d, &[], &mut None);
    });
    super::super::driver::real_fonts(&h.ctx);
    h.run_steps(4);
    assert_eq!(over(&mut h, "Pixel 8"), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "At the lake"), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "IMG_1.jpg"), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "Camera"), egui::CursorIcon::Default);
    assert_eq!(over(&mut h, "Trip"), egui::CursorIcon::PointingHand);
}

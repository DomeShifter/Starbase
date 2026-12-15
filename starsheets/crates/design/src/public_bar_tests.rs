//! Card 355 S3c: the public viewer's header. Wording and looks are James's how-to; here: which of
//! the badge and the Download button shows, and that nothing else is on the bar.
use super::*;
use egui_kittest::kittest::Queryable;

type Run = (bool, bool, bool); // (download allowed, dark, download clicked)

fn bar(download: bool, dark: bool) -> egui_kittest::Harness<'static, Run> {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 200.0)).build_ui_state(
        |ui, st: &mut Run| {
            let look = Look::pick(st.1);
            let out = show(ui, look, &Bar { app: "docs", name: "Budget 2027.docx", download: st.0, dark: st.1 });
            st.2 |= out.download;
        },
        (download, dark, false),
    );
    egui_extras::install_image_loaders(&h.ctx);
    crate::fonts::install_shared_faces(&h.ctx);
    h.run();
    h
}

#[test]
fn view_only_shows_the_badge_and_no_download() {
    for dark in [false, true] {
        let h = bar(false, dark);
        assert!(h.query_by_label("View only").is_some(), "badge (dark={dark})");
        assert!(h.query_by_label("Download").is_none(), "no Download (dark={dark})");
    }
}

#[test]
fn download_allowed_shows_the_button_and_no_badge() {
    for dark in [false, true] {
        let h = bar(true, dark);
        assert!(h.query_by_label("Download").is_some(), "Download (dark={dark})");
        assert!(h.query_by_label("View only").is_none(), "no badge (dark={dark})");
    }
}

#[test]
fn the_bar_has_the_name_and_the_note_and_exactly_the_one_button() {
    for allowed in [false, true] {
        let h = bar(allowed, false);
        assert!(h.query_by_label("Budget 2027.docx").is_some(), "the name");
        assert!(h.query_by_label("Shared with a public link").is_some(), "the note");
        let buttons: Vec<_> = h.query_all_by_role(egui::accesskit::Role::Button).collect();
        assert_eq!(buttons.len(), usize::from(allowed), "allowed={allowed}: only Download is a button, and only when allowed");
    }
}

#[test]
fn clicking_download_reports_it() {
    let mut h = bar(true, false);
    h.get_by_label("Download").click();
    h.run_steps(2);
    assert!(h.state().2, "the click comes back to the app");
}

#[test]
fn the_bar_is_the_header_height_and_text_is_at_least_12() {
    assert_eq!(HEIGHT, header::HEIGHT);
    assert!(BADGE_TEXT >= 12.0 && NOTE_TEXT >= 12.0);
}

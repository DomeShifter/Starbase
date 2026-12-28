//! The shared pieces of Slides' dialogs (Share, Version history, Insert image from Drive): the
//! same text box, list row, secondary button and footer as the other apps, each one named for the
//! test hook's `targets`. Kept apart from `dialogs.rs` (web only) so it is tested natively.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "used by the web-only dialogs"))]
use egui::{Response, Ui};
use starbase_design::half_written::Kept;
use starbase_design::ui::{self, Look};

thread_local! {
    static DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Called every frame by [`crate::theme::sync`]: the dialogs follow the person's colour scheme (card 121).
pub fn set_dark(dark: bool) {
    DARK.with(|d| d.set(dark));
}

/// The shared look for the current colour scheme (light or dark card), like the other apps' dialogs.
pub fn look() -> &'static Look {
    Look::pick(DARK.with(|d| d.get()))
}

/// A one-line text box the shared way. `salt` names it for tests and keeps two boxes apart. Who calls it says what
/// becomes of the words.
pub fn text_box(ui: &mut Ui, salt: &str, text: &mut dyn Kept, hint: &str) -> Response {
    let r = ui::text_field(ui, look(), salt, text, hint);
    crate::shell::target(ui.ctx(), salt, r.rect);
    r
}

/// An ordinary (not main) button, named for tests.
pub fn button(ui: &mut Ui, label: &str) -> Response {
    let r = ui.add(ui::secondary_button(look(), label));
    crate::shell::target(ui.ctx(), label, r.rect);
    r
}

/// One row of a list: label at the left, a dim detail at the right.
pub fn pick_row(ui: &mut Ui, label: &str, detail: Option<&str>) -> Response {
    ui::list_row(ui, look(), label, detail, false)
}
/// The dialog's buttons (Cancel left of the main one, main greyed unless `main_on`), each named
/// for tests. Returns the index of the one clicked. (Only the tests draw one now.)
#[cfg(test)]
pub fn footer(ui: &mut Ui, labels: &[&str], main_on: bool) -> Option<usize> {
    let rs = ui::dialog_footer(ui, look(), labels, main_on);
    for (l, r) in labels.iter().zip(&rs) {
        crate::shell::target(ui.ctx(), l, r.rect);
    }
    rs.iter().position(Response::clicked)
}

/// A dialog with nothing to confirm: one "Close" / "Cancel" button at the bottom right, in the
/// shared secondary look.
pub fn close_only(ui: &mut Ui, label: &str) -> bool {
    ui.add_space(starbase_design::current::space::XL - starbase_design::current::space::S);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| button(ui, label).clicked()).inner
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use starbase_design::half_written::Search;

    /// Card 91: Cancel sits left of the main button, a greyed main button does nothing, and the
    /// text box and buttons are named targets.
    #[test]
    fn footer_and_text_box() {
        let hit = std::cell::Cell::new(None);
        let mut text = String::new();
        let mut h = Harness::builder().with_size(egui::vec2(500.0, 300.0)).build_ui(|ui| {
            super::text_box(ui, "Search your images", &mut Search(&mut text), "Search");
            if let Some(i) = super::footer(ui, &["Cancel", "Done"], !text.is_empty()) {
                hit.set(Some(i));
            }
        });
        h.run();
        let t = crate::shell::targets(&h.ctx);
        let x = |k: &str| t[k].as_array().unwrap()[0].as_f64().unwrap();
        assert!(x("Cancel") < x("Done"), "Cancel must sit left of Done");
        assert!(t.get("Search your images").is_some());
        h.get_by_label("Done").click();
        h.run();
        assert_eq!(hit.get(), None, "a greyed main button does nothing");
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(hit.get(), Some(0));
    }

    #[test]
    fn close_only_is_named_and_clickable() {
        let hit = std::cell::Cell::new(false);
        let mut h = Harness::builder().with_size(egui::vec2(300.0, 120.0)).build_ui(|ui| {
            if super::close_only(ui, "Close") {
                hit.set(true);
            }
        });
        h.run();
        assert!(crate::shell::targets(&h.ctx).get("Close").is_some());
        h.get_by_label("Close").click();
        h.run();
        assert!(hit.get());
    }
}

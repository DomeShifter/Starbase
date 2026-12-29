//! Card 640: which of the shared states (`starbase_design::saved`) a presentation's page is in, and Retry.

use std::cell::Cell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starbase_design::save_rules::Next;

use super::*;

#[derive(Default)]
struct Page {
    saved: Saved,
    facts: Facts,
    view_only: bool,
    retry: bool,
    retried: Cell<u32>,
}

impl Drive for Page {
    fn name(&self) -> String {
        "Report.pptx".into()
    }
    fn saved(&self) -> Saved {
        self.saved.clone()
    }
    fn notice(&self) -> Option<String> {
        None
    }
    fn view_only(&self) -> bool {
        self.view_only
    }
    fn facts(&self) -> Facts {
        self.facts.clone()
    }
    fn can_retry(&self) -> bool {
        self.retry
    }
    fn retry_save(&self) {
        self.retried.set(self.retried.get() + 1);
    }
    fn home(&self) {}
    fn rename(&self, _stem: &str) {}
    fn pick_image(&self) {}
    fn take_picture(&self) -> Option<(String, Vec<u8>)> {
        None
    }
}

fn blank() -> SlideApp {
    let mut app = SlideApp::new(deckcraft_engine::Session::new(), Default::default()).with_chrome(crate::shell::chrome());
    app.run("file.new", json!({})).unwrap_or_default();
    app
}

fn window(page: Page) -> Harness<'static, (SlideApp, Shell, Page)> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, (app, shell, page): &mut (SlideApp, Shell, Page)| {
            starbase_design::header::note_root(ui);
            app.logic(ui.ctx());
            shell.ui(app, ui, Some(&*page));
            app.ui(ui);
        },
        (blank(), Shell::new(crate::theme::Mode::Light), page),
    );
    egui_extras::install_image_loaders(&h.ctx);
    h.run_steps(4);
    h
}

fn failed(answer: Result<u16, String>, step: Next, said: &str) -> Page {
    let mut page = Page { saved: Saved::Failed(format!("Not saved: {said}")), retry: true, ..Page::default() };
    page.facts.answered(&answer, &step, said, false);
    page
}

#[test]
fn each_state_of_the_page() {
    let app = blank();
    let kind = |page: &Page| save_info(&app, page).kind;
    assert_eq!(kind(&Page { saved: Saved::Saving, ..Page::default() }), Kind::Saving);
    assert_eq!(kind(&Page { view_only: true, ..Page::default() }), Kind::ViewOnly);
    assert_eq!(kind(&failed(Ok(401), Next::SignedOut, "")), Kind::SignedOut);
    assert_eq!(kind(&failed(Ok(403), Next::NotAllowed, "")), Kind::Refused);
    assert_eq!(kind(&failed(Err("no network".into()), Next::TryAgain(String::new()), "no network")), Kind::Offline);
    let full = save_info(&app, &failed(Ok(507), Next::TryAgain(String::new()), "The disk is full"));
    assert_eq!((full.kind, full.said.as_str()), (Kind::Problem, "The disk is full"));

    // In the Bin while it was open: read-only from then on; back again: why, and what to do.
    let mut page = Page { view_only: true, ..failed(Ok(404), Next::TryAgain(String::new()), "File not found") };
    page.facts.asked(false, true);
    assert_eq!(kind(&page), Kind::Gone);
    page.facts.asked(true, false);
    let back = save_info(&app, &page);
    assert_eq!((back.kind, back.why.as_str()), (Kind::ViewOnly, starbase_design::saved::BACK));
}

#[test]
fn retry_sends_the_kept_save() {
    let mut h = window(failed(Ok(507), Next::TryAgain(String::new()), "The disk is full"));
    assert!(h.query_by_label_contains("Can't save").is_some(), "control: it says so");
    h.get_by_label("Retry").click();
    h.run_steps(3);
    assert_eq!(h.state().2.retried.get(), 1);
}

#[test]
fn no_retry_where_it_cannot_help() {
    for page in [failed(Ok(401), Next::SignedOut, ""), failed(Err("no network".into()), Next::TryAgain(String::new()), "no network"), Page::default()]
    {
        assert!(window(page).query_by_label("Retry").is_none());
    }
}

/// Card 349: a page of something else answered the last save. The next one may hang: until it is answered the
/// title row goes on saying so, not only "Saving…".
#[test]
fn s349h_the_reason_stays_while_the_next_save_is_on_its_way() {
    use starbase_design::saved::FOREIGN;
    let app = blank();
    let page = Page { saved: Saved::Saving, ..failed(Err(FOREIGN.into()), Next::TryAgain(String::new()), FOREIGN) };
    let info = save_info(&app, &page);
    assert_eq!((info.kind, info.said.as_str()), (Kind::Problem, FOREIGN));
}

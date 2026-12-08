//! Card 312 S2: pictures reach the screen smoothly. Decoded pictures are uploaded a few a frame
//! (the ones on screen first), more requests are in flight, and a finished reply starts the next
//! queued request at once. Everything runs against a fake store that holds each reply until the
//! test finishes it, with the real grid drawn by egui (no browser, no GPU).
use super::*;
use crate::store::{Done, Store};
use std::cell::RefCell;
use std::rc::Rc;

/// Holds every GET: the test finishes it with a status when it likes.
#[derive(Default)]
struct Held {
    calls: RefCell<Vec<(String, Option<Done>)>>,
}

impl Held {
    fn urls(&self) -> Vec<String> {
        self.calls.borrow().iter().map(|c| c.0.clone()).collect()
    }
    /// Id of request `n` (`api/files/ID/picture?v=` or `api/photos/thumb/ID/SIZE`).
    fn id(&self, n: usize) -> String {
        id_of(&self.calls.borrow()[n].0)
    }
    /// Answers request `n` with `status` (as the browser would, outside any frame).
    fn finish(&self, n: usize, status: u16) {
        let done = self.calls.borrow_mut()[n].1.take().expect("already finished");
        done(Ok((status, Vec::new())));
    }
}

fn id_of(url: &str) -> String {
    let rest = url.strip_prefix("api/files/").or_else(|| url.strip_prefix("api/photos/thumb/")).unwrap_or(url);
    rest.split(['/', '?']).next().unwrap_or("").to_string()
}

impl Store for Held {
    fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        // Main's upload-resume list is not a picture request: these tests count pictures only.
        if url.starts_with("api/files/uploads") {
            return;
        }
        self.calls.borrow_mut().push((url.to_string(), Some(done)));
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
    fn has_photos(&self) -> bool {
        true
    }
}

struct Rig {
    ctx: egui::Context,
    store: Backend,
    held: Rc<Held>,
    pm: PhotoMode,
    t: f64,
}

impl Rig {
    /// `n` pictures, 300 x 200, ids p000.. (opened from Drive, so the flat grid and plain urls).
    fn new(n: usize) -> Rig {
        let held = Rc::new(Held::default());
        let mut pm = PhotoMode { drive_viewer: true, ..Default::default() };
        pm.pics = (0..n)
            .map(|i| Pic { id: format!("p{i:03}"), modified: 1_000_000_000 - i as i64, width: 300, height: 200, ..Default::default() })
            .collect();
        Rig { ctx: egui::Context::default(), store: Backend(held.clone()), held, pm, t: 10.0 }
    }

    /// One frame: the inbox first (as `logic` does), then the grid is drawn.
    fn frame(&mut self, draw: bool) {
        self.t += 0.016;
        let input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
            ..Default::default()
        };
        let (pm, store) = (&mut self.pm, &self.store);
        let mut out = self.ctx.run_ui(input, |ui| {
            pm.logic(&ui.ctx().clone(), store, None);
            if draw {
                pm.grid(ui, store);
            }
        });
        out.textures_delta.clear();
    }

    /// A decoded picture for `id` arrives (what `decode` pushes), size SMALL.
    fn decoded(&self, id: &str) {
        let img = egui::ColorImage::new([8, 8], vec![Color32::RED; 64]);
        PhotoMode::push(&self.pm.inbox, &self.ctx, Got::Image((id.to_string(), SMALL), Some(img)));
    }
}

/// 30 decoded pictures arriving in one frame: at most UPLOADS_PER_FRAME become textures a frame,
/// all 30 within 8 frames; the frame counter shows no frame over the budget.
#[test]
fn thirty_pictures_in_one_frame_are_uploaded_four_a_frame() {
    let mut r = Rig::new(30);
    r.frame(false);
    for i in 0..30 {
        r.decoded(&format!("p{i:03}"));
    }
    let per = stats::UPLOADS_PER_FRAME;
    r.frame(false);
    assert!(r.pm.tex.len() <= per, "first frame uploaded {} textures, budget {per}", r.pm.tex.len());
    let mut frames = 1;
    while r.pm.tex.len() < 30 && frames < 8 {
        r.frame(false);
        frames += 1;
    }
    assert_eq!(r.pm.tex.len(), 30, "all 30 within 8 frames");
    r.frame(false);
    assert_eq!(r.pm.stats.max_uploads_frame, per);
    assert_eq!(r.pm.stats.frames_over_budget, 0);
}

/// The first requests of a frame are the ones on screen; their pictures, arriving last, still get
/// the first uploads.
#[test]
fn pictures_on_screen_are_uploaded_first() {
    let mut r = Rig::new(200);
    r.frame(true);
    let first = r.held.urls().len();
    assert!(first >= 6);
    let on_screen: Vec<String> = (0..4).map(|n| r.held.id(n)).collect();
    // 40 off-screen pictures arrived earlier, then the four on screen.
    for i in 100..140 {
        r.decoded(&format!("p{i:03}"));
    }
    for id in &on_screen {
        r.decoded(id);
    }
    r.frame(true);
    for id in &on_screen {
        assert!(r.pm.tex.has(&(id.clone(), SMALL)), "{id} is on screen and was not uploaded first");
    }
    assert!(r.pm.tex.len() <= stats::UPLOADS_PER_FRAME, "{} uploaded in one frame", r.pm.tex.len());
}

/// A picture waiting for its upload that nobody wants for 2 s and is not on screen is dropped.
#[test]
fn a_waiting_picture_nobody_wants_any_more_is_dropped() {
    let mut r = Rig::new(30);
    r.frame(false);
    for i in 0..30 {
        r.decoded(&format!("p{i:03}"));
    }
    r.frame(false);
    r.t += 3.0;
    for _ in 0..8 {
        r.frame(false);
    }
    assert!(r.pm.tex.len() <= stats::UPLOADS_PER_FRAME * 3, "{} textures: unwanted ones should have been dropped", r.pm.tex.len());
    assert!(r.pm.tex.len() < 30);
}

/// More requests in flight than before (the browser's own queue must not run dry).
#[test]
fn at_least_twelve_pictures_are_asked_for_at_once() {
    let mut r = Rig::new(200);
    r.frame(true);
    assert_eq!(r.held.urls().len(), AT_ONCE, "{:?}", r.held.urls());
    assert!(AT_ONCE >= 12, "AT_ONCE is {AT_ONCE}");
}

/// A reply starts the next queued request in the callback itself: no frame in between.
#[test]
fn a_finished_reply_starts_the_next_request_without_a_frame() {
    let mut r = Rig::new(200);
    r.frame(true);
    let sent = r.held.urls().len();
    r.held.finish(0, 202); // the server is still making it
    assert_eq!(r.held.urls().len(), sent + 1, "the callback should have sent the next one");
}

/// Scrolled past: keys queued but not sent are not sent once the grid shows other pictures.
#[test]
fn queued_requests_for_scrolled_past_pictures_are_not_sent() {
    let mut r = Rig::new(400);
    r.frame(true);
    let sent = r.held.urls().len();
    // Scroll far down: the grid now wants other pictures (the old ones are not called any more).
    r.frame(false);
    for i in 300..310 {
        r.pm.want(&r.ctx.clone(), &r.store, i, SMALL);
    }
    r.held.finish(0, 202);
    r.held.finish(1, 202);
    let urls = r.held.urls();
    assert!(urls.len() >= sent + 2, "the freed slots were not used");
    for u in &urls[sent..] {
        let n: usize = id_of(u)[1..].parse().unwrap();
        assert!((300..310).contains(&n), "{u} was queued before the scroll and sent after it");
    }
}

/// The viewer's big picture is asked for before queued grid pictures.
#[test]
fn the_viewers_picture_goes_before_queued_grid_pictures() {
    let mut r = Rig::new(200);
    r.frame(true);
    let sent = r.held.urls().len();
    r.frame(false);
    for i in 100..110 {
        r.pm.want(&r.ctx.clone(), &r.store, i, SMALL);
    }
    r.pm.want(&r.ctx.clone(), &r.store, 5, LARGE);
    r.held.finish(0, 202);
    let urls = r.held.urls();
    assert_eq!(urls.len(), sent + 1);
    assert!(urls[sent].contains("p005"), "sent {} first", urls[sent]);
}

/// A 202 is asked again after RETRY, not before.
#[test]
fn not_yet_is_asked_again_after_the_retry_time() {
    let mut r = Rig::new(3);
    r.frame(true);
    let id = r.held.id(0);
    let n = r.held.urls().len();
    r.held.finish(0, 202);
    r.frame(true);
    assert!(!r.held.urls()[n..].iter().any(|u| id_of(u) == id), "asked again at once");
    r.t += RETRY + 0.1;
    r.frame(true);
    assert!(r.held.urls()[n..].iter().any(|u| id_of(u) == id), "not asked again after RETRY");
}

/// A failed request is marked failed and never asked again in a loop.
#[test]
fn a_failed_request_is_not_asked_again() {
    let mut r = Rig::new(3);
    r.frame(true);
    let id = r.held.id(0);
    r.held.finish(0, 500);
    for _ in 0..5 {
        r.frame(true);
    }
    assert!(r.pm.failed.contains(&(id.clone(), SMALL)));
    assert_eq!(r.held.urls().iter().filter(|u| id_of(u) == id).count(), 1);
}

/// Another folder: waiting pictures and queued requests are forgotten.
#[test]
fn switching_folder_clears_the_waiting_pictures_and_the_queue() {
    let mut r = Rig::new(200);
    r.frame(true);
    let sent = r.held.urls().len();
    for i in 100..130 {
        r.decoded(&format!("p{i:03}"));
    }
    r.frame(false);
    let have = r.pm.tex.len();
    assert!(have <= stats::UPLOADS_PER_FRAME, "{have} uploaded in one frame");
    r.pm.reset_folder();
    r.held.finish(0, 202);
    for _ in 0..8 {
        r.frame(false);
    }
    assert_eq!(r.pm.tex.len(), have, "waiting pictures of the old folder were uploaded");
    assert_eq!(r.held.urls().len(), sent, "a queued request of the old folder was sent");
}

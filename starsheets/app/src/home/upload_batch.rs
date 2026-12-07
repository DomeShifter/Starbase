//! One overall upload progress for everything that is sent from this device (card 193, slice 3):
//! Photos > Upload, Drive > Upload and Drive > Upload folder all fill ONE [`UploadBatch`] and draw
//! it with the same bar ([`UploadBatch::show`]). The model is plain data (no egui, no network), so
//! it is tested without a screen. Two at a time, a failed file is tried again a few times and then
//! waits for "Retry".
//!
//! Slices 4 and 5 plug in here: resume parks the files that did not finish as
//! [`Status::WaitingToResume`] (shown as "n uploads waiting to resume" with Cancel, not counted in
//! Storage used) and `set_sent` feeds the byte progress chunk by chunk; the duplicate check marks
//! files [`Status::Skipped`] through `answer`.

use std::rc::Rc;

use egui::{RichText, Ui};
use serde_json::Value as Json;

use crate::house;
use crate::store::{Backend, Method, enc};
use crate::theme;

const AT_ONCE: usize = 2;
const TRIES: u32 = 3;
/// Most failed files listed by name; the rest are counted ("and 40 more").
const FAILED_SHOWN: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) enum Status {
    Waiting,
    Sending,
    Done,
    /// Not sent: the same file is already there.
    Skipped,
    Failed(String),
    /// Did not finish when the page was closed; "pick the same files again" carries on (slice 4).
    WaitingToResume,
}

#[derive(Debug)]
pub(in crate::home) struct Item {
    /// Stays the same when other files are removed (answers come back by it).
    pub id: usize,
    pub name: String,
    pub folder: String,
    pub size: u64,
    /// Bytes of this file already at the server (grows chunk by chunk from slice 4).
    sent: u64,
    /// Kept until it is saved, for a retry.
    bytes: Option<Rc<Vec<u8>>>,
    skip_dup: bool,
    pub status: Status,
    pub tries: u32,
    retry_at: f64,
}

/// What the caller must now send.
pub(in crate::home) struct Send {
    pub id: usize,
    pub name: String,
    pub folder: String,
    pub bytes: Rc<Vec<u8>>,
    pub skip_dup: bool,
}

#[derive(Default)]
pub(in crate::home) struct UploadBatch {
    pub items: Vec<Item>,
    next_id: usize,
    /// Something was saved since the caller last looked at the folder.
    dirty: bool,
}

impl UploadBatch {
    /// Lines a file up. `skip_dup`: the server reports (and does not save) a copy already in the folder.
    pub fn add(&mut self, folder: &str, name: String, bytes: Vec<u8>, skip_dup: bool) {
        let id = self.next_id;
        self.next_id += 1;
        let size = bytes.len() as u64;
        self.items.push(Item {
            id,
            name,
            folder: folder.to_string(),
            size,
            sent: 0,
            bytes: Some(Rc::new(bytes)),
            skip_dup,
            status: Status::Waiting,
            tries: 0,
            retry_at: 0.0,
        });
    }

    fn count(&self, f: impl Fn(&Status) -> bool) -> usize {
        self.items.iter().filter(|u| f(&u.status)).count()
    }
    pub fn total(&self) -> usize {
        self.items.len()
    }
    pub fn done(&self) -> usize {
        self.count(|s| *s == Status::Done)
    }
    pub fn skipped(&self) -> usize {
        self.count(|s| *s == Status::Skipped)
    }
    pub fn failed(&self) -> usize {
        self.count(|s| matches!(s, Status::Failed(_)))
    }
    pub fn resumable(&self) -> usize {
        self.count(|s| *s == Status::WaitingToResume)
    }
    /// Still to be sent or being sent now.
    pub fn busy(&self) -> bool {
        self.count(|s| matches!(s, Status::Waiting | Status::Sending)) > 0
    }
    pub fn bytes_total(&self) -> u64 {
        self.items.iter().map(|u| u.size).sum()
    }
    /// Bytes at the server: finished and skipped files whole, the one being sent as far as known.
    pub fn bytes_done(&self) -> u64 {
        self.items
            .iter()
            .map(|u| match u.status {
                Status::Done | Status::Skipped => u.size,
                _ => u.sent.min(u.size),
            })
            .sum()
    }
    /// 0..=1 for the bar: by bytes, and by files when every file is empty.
    pub fn fraction(&self) -> f32 {
        let total = self.bytes_total();
        if total == 0 {
            let settled = self.count(|s| matches!(s, Status::Done | Status::Skipped | Status::Failed(_)));
            return if self.items.is_empty() { 0.0 } else { settled as f32 / self.items.len() as f32 };
        }
        (self.bytes_done() as f64 / total as f64) as f32
    }

    /// Takes the files that may start now (two at a time), marking them as sending.
    pub fn next_to_send(&mut self, now: f64) -> Vec<Send> {
        let mut sending = self.count(|s| *s == Status::Sending);
        let mut out = Vec::new();
        for u in &mut self.items {
            if sending >= AT_ONCE {
                break;
            }
            if u.status != Status::Waiting || u.retry_at > now {
                continue;
            }
            let Some(bytes) = u.bytes.clone() else { continue };
            u.status = Status::Sending;
            u.tries += 1;
            sending += 1;
            out.push(Send { id: u.id, name: u.name.clone(), folder: u.folder.clone(), bytes, skip_dup: u.skip_dup });
        }
        out
    }

    /// A file waits for its next try (so the caller keeps asking).
    pub fn retry_pending(&self, now: f64) -> bool {
        self.items.iter().any(|u| u.status == Status::Waiting && u.retry_at > now)
    }

    /// The answer for file `id`: Ok(true) = the server already had it, Ok(false) = saved.
    pub fn answer(&mut self, id: usize, r: Result<bool, String>, now: f64) {
        let Some(u) = self.items.iter_mut().find(|u| u.id == id) else { return };
        match r {
            Ok(dup) => {
                u.status = if dup { Status::Skipped } else { Status::Done };
                u.sent = u.size;
                u.bytes = None;
                self.dirty |= !dup;
            }
            Err(_) if u.tries < TRIES => {
                u.status = Status::Waiting;
                u.retry_at = now + 2.0 * u.tries as f64;
            }
            Err(e) => u.status = Status::Failed(e),
        }
    }

    /// Bytes of file `id` that reached the server so far (slice 4: after each chunk).
    #[allow(dead_code)]
    pub fn set_sent(&mut self, id: usize, sent: u64) {
        if let Some(u) = self.items.iter_mut().find(|u| u.id == id) {
            u.sent = sent;
        }
    }

    /// Slice 4: the page was closed, so what did not finish waits for the same files to be picked again.
    #[allow(dead_code)]
    pub fn park_unfinished(&mut self) {
        for u in &mut self.items {
            if matches!(u.status, Status::Waiting | Status::Sending) {
                u.status = Status::WaitingToResume;
            }
        }
    }

    /// Back to waiting for a failed file.
    pub fn retry(&mut self, id: usize) {
        if let Some(u) = self.items.iter_mut().find(|u| u.id == id && matches!(u.status, Status::Failed(_))) {
            u.status = Status::Waiting;
            u.tries = 0;
            u.retry_at = 0.0;
        }
    }

    /// Cancel: files not started and files waiting to resume are dropped; a file being sent finishes.
    pub fn cancel(&mut self) {
        self.items.retain(|u| !matches!(u.status, Status::Waiting | Status::WaitingToResume));
    }

    /// Clear: the finished lines go, failed files and unfinished uploads stay.
    pub fn clear(&mut self) {
        self.items.retain(|u| matches!(u.status, Status::Failed(_) | Status::WaitingToResume));
    }

    /// True once after files were saved and nothing is left going: the caller lists the folder again.
    pub fn take_saved(&mut self) -> bool {
        if self.dirty && !self.busy() {
            self.dirty = false;
            return true;
        }
        false
    }

    /// Starts what can start. `answer` is called (later, from the network's callback) with the file's
    /// id and the result, and must hand it to [`UploadBatch::answer`].
    pub fn pump(&mut self, ctx: &egui::Context, store: &Backend, now: f64, answer: impl Fn(usize, Result<bool, String>) + Clone + 'static) {
        for s in self.next_to_send(now) {
            let mut url = format!("api/files?name={}&folder={}&as_is=1", enc(&s.name), enc(&s.folder));
            if s.skip_dup {
                url.push_str("&skip_dup=1");
            }
            let (answer, id) = (answer.clone(), s.id);
            store.call(
                ctx,
                Method::Post,
                &url,
                Some((*s.bytes).clone()),
                Box::new(move |a| {
                    answer(
                        id,
                        match a {
                            Ok((200, b)) if serde_json::from_slice::<Json>(&b).is_ok_and(|v| v["duplicate"] == true) => Ok(true),
                            Ok((200 | 201, _)) => Ok(false),
                            Ok((c, _)) => Err(format!("the server said {c}")),
                            Err(e) => Err(e),
                        },
                    );
                }),
            );
        }
        if self.retry_pending(now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// The one progress bar, used by Photos and Drive alike: "Uploading 4,210 of 15,000", the bar by
    /// bytes, only the files being sent and the failed ones by name (never 15,000 rows).
    pub fn show(&mut self, ui: &mut Ui) {
        if self.items.is_empty() {
            return;
        }
        let (total, resumable) = (self.total(), self.resumable());
        let (done, skipped, failed) = (self.done(), self.skipped(), self.failed());
        let busy = self.busy();
        let (mut retry, mut clear, mut cancel) = (None, false, false);
        ui.add_space(house::S);
        house::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut head = if busy {
                format!("Uploading {} of {}", commas(done + skipped + failed), commas(total))
            } else {
                format!("Uploaded {} of {}", commas(done), commas(total))
            };
            if skipped > 0 {
                head.push_str(&format!(" · {} already here", commas(skipped)));
            }
            if failed > 0 {
                head.push_str(&format!(" · {} failed", commas(failed)));
            }
            ui.label(RichText::new(head).size(house::BODY).color(theme::text()));
            ui.add(egui::ProgressBar::new(self.fraction()).desired_height(8.0).fill(super::ACCENT));
            if self.bytes_total() > 0 {
                let words = format!("{} of {}", bytes_words(self.bytes_done()), bytes_words(self.bytes_total()));
                ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
            }
            ui.add_space(house::S);
            for u in self.items.iter().filter(|u| u.status == Status::Sending) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&u.name).size(house::NOTE).color(theme::text()));
                    ui.label(RichText::new("uploading…").size(house::NOTE).color(theme::text_dim()));
                });
            }
            for u in self.items.iter().filter(|u| matches!(u.status, Status::Failed(_))).take(FAILED_SHOWN) {
                let Status::Failed(e) = &u.status else { continue };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&u.name).size(house::NOTE).color(theme::text()));
                    ui.label(RichText::new(format!("failed ({e})")).size(house::NOTE).color(house::ERROR));
                    if ui.add(house::link("Retry")).clicked() {
                        retry = Some(u.id);
                    }
                });
            }
            if failed > FAILED_SHOWN {
                ui.label(RichText::new(format!("and {} more failed", commas(failed - FAILED_SHOWN))).size(house::NOTE).color(house::ERROR));
            }
            if resumable > 0 {
                let words = if resumable == 1 {
                    "1 upload waiting to resume".to_string()
                } else {
                    format!("{} uploads waiting to resume", commas(resumable))
                };
                ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
            }
            ui.horizontal(|ui| {
                if (busy || resumable > 0) && ui.add(house::link("Cancel")).clicked() {
                    cancel = true;
                }
                if !busy && ui.add(house::link("Clear")).clicked() {
                    clear = true;
                }
            });
        });
        if let Some(id) = retry {
            self.retry(id);
        }
        if cancel {
            self.cancel();
        }
        if clear {
            self.clear();
        }
    }

    /// The test hook's view of the batch (web test scripts read it).
    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        let name = |s: &Status| match s {
            Status::Waiting => "waiting".to_string(),
            Status::Sending => "sending".to_string(),
            Status::Done => "done".to_string(),
            Status::Skipped => "duplicate".to_string(),
            Status::WaitingToResume => "waiting to resume".to_string(),
            Status::Failed(e) => format!("failed: {e}"),
        };
        serde_json::json!({
            "total": self.total(), "busy": self.busy(), "done": self.done(), "skipped": self.skipped(), "failed": self.failed(),
            "bytes_done": self.bytes_done(), "bytes_total": self.bytes_total(),
            "files": self.items.iter().map(|u| serde_json::json!({"name": u.name, "state": name(&u.status), "tries": u.tries})).collect::<Vec<_>>(),
        })
    }
}

/// 15000 -> "15,000".
fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn bytes_words(b: u64) -> String {
    let (mut v, units, mut i) = (b as f64, ["B", "KB", "MB", "GB", "TB"], 0);
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", units[i]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn batch(n: usize, size: usize) -> UploadBatch {
        let mut b = UploadBatch::default();
        for i in 0..n {
            b.add("ann/Trip", format!("p{i}.jpg"), vec![0; size], true);
        }
        b
    }

    #[test]
    fn files_are_counted_and_two_go_at_once() {
        let mut b = batch(5, 100);
        assert_eq!((b.total(), b.done(), b.busy()), (5, 0, true));
        let first = b.next_to_send(0.0);
        assert_eq!(first.len(), 2);
        assert!(b.next_to_send(0.0).is_empty(), "never more than two in flight");
        b.answer(first[0].id, Ok(false), 1.0);
        assert_eq!(b.done(), 1);
        assert_eq!(b.next_to_send(1.0).len(), 1, "a free place is filled at once");
        assert_eq!(commas(15000), "15,000");
        assert_eq!(commas(7), "7");
    }

    #[test]
    fn bytes_progress_counts_finished_skipped_and_partly_sent() {
        let mut b = batch(3, 100);
        let s = b.next_to_send(0.0);
        assert_eq!(b.bytes_total(), 300);
        assert_eq!(b.bytes_done(), 0);
        b.answer(s[0].id, Ok(false), 0.0);
        b.answer(s[1].id, Ok(true), 0.0);
        assert_eq!((b.done(), b.skipped(), b.bytes_done()), (1, 1, 200));
        let last = b.next_to_send(0.0);
        b.set_sent(last[0].id, 50);
        assert_eq!(b.bytes_done(), 250);
        assert!((b.fraction() - 250.0 / 300.0).abs() < 1e-6);
        assert!(!b.take_saved(), "still busy: no refresh yet");
        b.answer(last[0].id, Ok(false), 0.0);
        assert!(b.take_saved() && !b.take_saved(), "one refresh when the batch is through");
    }

    #[test]
    fn a_failed_file_is_tried_three_times_then_waits_for_retry() {
        let mut b = batch(1, 10);
        for round in 0..3 {
            let s = b.next_to_send(100.0 * round as f64);
            assert_eq!(s.len(), 1, "try {}", round + 1);
            b.answer(s[0].id, Err("down".into()), 100.0 * round as f64);
        }
        assert_eq!((b.failed(), b.busy()), (1, false));
        assert!(b.next_to_send(1000.0).is_empty());
        let id = b.items[0].id;
        b.retry(id);
        assert_eq!(b.next_to_send(1000.0).len(), 1);
        // A wait between tries: not before the time.
        let mut c = batch(1, 10);
        let s = c.next_to_send(0.0);
        c.answer(s[0].id, Err("x".into()), 0.0);
        assert!(c.next_to_send(1.0).is_empty() && c.retry_pending(1.0));
        assert_eq!(c.next_to_send(2.5).len(), 1);
    }

    #[test]
    fn cancel_drops_what_has_not_started_and_keeps_what_is_sending() {
        let mut b = batch(4, 10);
        let s = b.next_to_send(0.0);
        b.park_unfinished_waiting_only();
        b.cancel();
        assert_eq!(b.total(), 2, "the two being sent stay");
        b.answer(s[0].id, Ok(false), 0.0);
        b.answer(s[1].id, Ok(false), 0.0);
        assert_eq!((b.done(), b.busy(), b.resumable()), (2, false, 0));
        b.clear();
        assert_eq!(b.total(), 0);
    }

    impl UploadBatch {
        /// Test helper: only the not-yet-started files wait to resume.
        fn park_unfinished_waiting_only(&mut self) {
            for u in &mut self.items {
                if u.status == Status::Waiting {
                    u.status = Status::WaitingToResume;
                }
            }
        }
    }

    #[test]
    fn unfinished_uploads_are_shown_and_do_not_count_as_done() {
        let mut b = batch(3, 10);
        b.park_unfinished();
        assert_eq!((b.resumable(), b.done(), b.busy(), b.bytes_done()), (3, 0, false, 0));
        b.clear();
        assert_eq!(b.total(), 3, "Clear keeps them");
        b.cancel();
        assert_eq!(b.total(), 0);
    }

    fn harness(b: UploadBatch) -> egui_kittest::Harness<'static, UploadBatch> {
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(700.0, 600.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, b: &mut UploadBatch| b.show(ui), b);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h
    }

    #[test]
    fn the_bar_says_how_many_of_how_many_and_lists_no_15000_rows() {
        let mut b = batch(15_000, 1);
        let s = b.next_to_send(0.0);
        b.answer(s[0].id, Ok(false), 0.0);
        let mut h = harness(b);
        h.run();
        h.get_by_label("Uploading 1 of 15,000");
        h.get_by_label("1 B of 14.6 KB");
        h.get_by_label("p1.jpg");
        assert!(h.query_by_label_contains("p2.jpg").is_none(), "only the file being sent has a line");
        assert!(h.query_by_label_contains("p5000.jpg").is_none());
        h.get_by_label("Cancel");
    }

    #[test]
    fn a_failed_file_shows_with_retry_and_cancel_clears_the_waiting_ones() {
        let mut b = batch(2, 10);
        let s = b.next_to_send(0.0);
        b.answer(s[1].id, Ok(false), 0.0);
        b.answer(s[0].id, Err("the server said 500".into()), 0.0);
        for r in 1..3 {
            let t = 100.0 * r as f64;
            let again = b.next_to_send(t);
            b.answer(again[0].id, Err("the server said 500".into()), t);
        }
        b.add("ann/Trip", "late.jpg".into(), vec![0; 10], true);
        let mut h = harness(b);
        h.run();
        h.get_by_label_contains("1 failed");
        h.get_by_label("p0.jpg");
        h.get_by_label("failed (the server said 500)");
        h.get_by_label("Retry").click();
        h.run();
        assert!(h.query_by_label("Retry").is_none());
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(h.state().total(), 1, "only the finished file is left");
    }

    #[test]
    fn waiting_to_resume_has_its_own_line_and_a_cancel() {
        let mut b = batch(2, 10);
        b.park_unfinished();
        let mut h = harness(b);
        h.run();
        h.get_by_label("2 uploads waiting to resume");
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(h.state().total(), 0);
    }

    /// Drive: Upload puts the file on the same bar Photos uses (no POST of its own any more).
    #[test]
    fn drive_shows_the_bar_for_upload_and_upload_folder() {
        let ctx = egui::Context::default();
        let mut home = super::super::Home { view: Some(super::super::View::Mine("ann".into())), ..Default::default() };
        home.upload(&ctx, "a.txt".into(), vec![1; 10]);
        home.upload(&ctx, "b.txt".into(), vec![1; 10]);
        // Upload folder hands its files over the same way (its folder part decides the Drive folder).
        home.inbox.borrow_mut().push(super::super::Reply::UploadFiles(vec![("ann/Pics".into(), "c.jpg".into(), vec![1; 5])]));
        let replies: Vec<_> = std::mem::take(&mut *home.inbox.borrow_mut());
        for r in replies {
            if let super::super::Reply::UploadFiles(files) = r {
                for (folder, name, bytes) in files {
                    home.uploads.add(&folder, name, bytes, false);
                }
            }
        }
        assert_eq!(home.uploads.total(), 3);
        assert!(home.uploads.items.iter().all(|u| u.status == Status::Waiting), "queued, not fired off");
        assert_eq!(home.uploads.items[2].folder, "ann/Pics");
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, h: &mut super::super::Home| h.main_ui(ui), home);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run();
        h.get_by_label("Uploading 0 of 3");
        h.get_by_label("0 B of 25 B");
        h.get_by_label("Cancel");
    }

    /// Click-by-label (label_targets.rs): the uploads panel's "Cancel" link registers no test-hook target, yet the hook's `targets`
    /// lists it by its label, at the link's own spot, and clicking there cancels the uploads.
    #[test]
    fn an_unregistered_link_is_clickable_by_its_label() {
        let mut b = UploadBatch::default();
        for i in 0..3 {
            b.add("ann/Trip", format!("p{i}.jpg"), vec![0; 10], true);
        }
        let mut h = harness(b);
        crate::label_targets::install(&h.ctx);
        h.run();
        let t = crate::house::targets(&h.ctx);
        let at = t.get("Cancel").and_then(|v| v.as_array()).expect("Cancel is listed by label");
        let (x, y) = (at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
        let rect = h.get_by_label("Cancel").rect();
        assert!(rect.contains(egui::pos2(x, y)), "the spot {x},{y} is on the link {rect:?}");
        // A real click at that spot, as the browser scripts do.
        h.event(egui::Event::PointerMoved(egui::pos2(x, y)));
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: egui::pos2(x, y),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run();
        }
        assert_eq!(h.state().total(), 0, "Cancel dropped the waiting uploads");
    }
}

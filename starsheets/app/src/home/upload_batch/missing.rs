//! Card 701: the files that did not arrive. Every one of them is named with its folder and the
//! reason, however many there are, until the person sends it again or puts it away.

use super::*;

/// Files with a line (and a Retry) of their own; the names after those stand together, by reason.
const ROWS: usize = 200;
/// The lists scroll when they are taller than this.
const HEIGHT: f32 = 240.0;
/// Why a file is left out that was picked, and not sent when Cancel was clicked.
const CANCELLED: &str = "you cancelled before it was sent";
/// The same for a file that was sent, and no answer came back.
const MAYBE_THERE: &str = "you cancelled; it may be there already";

/// "Trip/a.jpg": where the person finds the file. `shown` has its path when a folder was picked;
/// else the last folder of the place it goes to. A top folder can be an id: the name alone.
fn path_of(folder: &str, shown: &str) -> String {
    match folder.rsplit_once('/') {
        Some((_, last)) if !shown.contains('/') => format!("{last}/{shown}"),
        _ => shown.to_string(),
    }
}

/// Names under the reason they share, in the order they come.
fn by_reason(all: impl Iterator<Item = (String, String)>) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (why, name) in all {
        match out.iter_mut().find(|(w, _)| *w == why) {
            Some((_, names)) => names.push(name),
            None => out.push((why, vec![name])),
        }
    }
    out
}

fn note(ui: &mut Ui, words: String, color: egui::Color32) {
    ui.add(starbase_design::ui::copyable(RichText::new(words).size(house::NOTE).color(color)));
}

impl Item {
    pub(super) fn path(&self) -> String {
        path_of(&self.folder, &self.shown)
    }

    /// Why it is not there, for a file that failed or waits to go on.
    pub(super) fn missing(&self) -> Option<String> {
        match &self.status {
            Status::Failed(e) if self.maybe_there.is_some() => Some(format!("failed ({}; it may be there already)", e.trim_end_matches('.'))),
            Status::Failed(e) => Some(format!("failed ({e})")),
            Status::WaitingToResume => {
                let sent = format!("{} of {} sent", bytes_words(self.sent), bytes_words(self.size));
                Some(match &self.error {
                    Some(e) if self.bytes.is_some() && self.retry_at > 0.0 => format!("{sent}, tries again by itself ({e})"),
                    _ => format!("{sent}, waiting to resume"),
                })
            }
            _ => None,
        }
    }
}

impl LeftOut {
    fn path(&self) -> String {
        path_of(self.to.rsplit_once('/').map_or("", |(folder, _)| folder), &self.name)
    }
}

impl UploadBatch {
    /// "Retry all".
    pub fn retry_all(&mut self) {
        let failed: Vec<usize> = self.items.iter().filter(|u| matches!(u.status, Status::Failed(_))).map(|u| u.id).collect();
        for id in failed {
            self.retry(id);
        }
    }

    /// Drops the files `gone` picks, and names each as left out.
    fn cancel_where(&mut self, gone: impl Fn(&Item) -> bool) {
        for u in self.items.iter().filter(|u| gone(u)) {
            let why = match u.status {
                Status::Reading => STOPPED,
                _ if u.maybe_there.is_some() => MAYBE_THERE,
                _ => CANCELLED,
            };
            self.refused.push(LeftOut { name: u.shown.clone(), why: why.into(), to: format!("{}/{}", u.folder, u.name) });
        }
        self.drop_where(gone);
    }

    /// Cancel: files not started and files waiting to resume are dropped (with their server
    /// parts), each named as left out; a file being sent finishes. A file still being read, also
    /// one whose read never answers, ends here too.
    pub fn cancel(&mut self) {
        let gone = |s: &Status| matches!(s, Status::Reading | Status::Waiting | Status::WaitingToResume | Status::Checking | Status::Duplicate);
        let ids: Vec<usize> = self.items.iter().filter(|u| gone(&u.status)).map(|u| u.id).collect();
        self.cancel_where(|u| gone(&u.status) || u.twin.is_some_and(|t| ids.contains(&t)));
    }

    /// The Cancel on the "waiting to resume" line: only those (their server parts are deleted).
    pub fn cancel_waiting_to_resume(&mut self) {
        self.cancel_where(|u| u.status == Status::WaitingToResume);
    }

    /// Clear: the finished lines, the failed files (with their server parts, or they would be back
    /// after a reload) and the left-out message go. Unfinished uploads stay.
    pub fn clear(&mut self) {
        // One skipped because its twin was to be sent goes on by itself when that one failed.
        self.free_twins();
        self.drop_where(|u| matches!(u.status, Status::Done | Status::Skipped | Status::Failed(_)));
        self.refused.clear();
        self.drop_failed = false;
    }

    /// The files that failed or wait to go on, each with its reason. The one whose Retry was clicked.
    pub(super) fn show_missing(&self, ui: &mut Ui) -> Option<usize> {
        let mut retry = None;
        let all: Vec<(&Item, String)> = self.items.iter().filter_map(|u| Some((u, u.missing()?))).collect();
        if all.is_empty() {
            return None;
        }
        let color = |u: &Item| if matches!(u.status, Status::Failed(_)) { house::ERROR } else { theme::text_dim() };
        egui::ScrollArea::vertical().id_salt("upload_missing").max_height(HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
            for (u, why) in all.iter().take(ROWS) {
                ui.horizontal_wrapped(|ui| {
                    note(ui, u.path(), theme::text());
                    note(ui, why.clone(), color(u));
                    if matches!(u.status, Status::Failed(_)) && ui.add(house::link("Retry")).clicked() {
                        retry = Some(u.id);
                    }
                });
            }
            for (why, names) in by_reason(all.iter().skip(ROWS).map(|(u, why)| (why.clone(), u.path()))) {
                note(ui, format!("{why}: {}", names.join(", ")), house::ERROR);
            }
        });
        retry
    }

    /// The files left out, by name, one line for each reason. Every name is there (a long list
    /// scrolls): this is the only place that says which files are missing.
    pub(super) fn show_left_out(&self, ui: &mut Ui) {
        if self.refused.is_empty() {
            return;
        }
        egui::ScrollArea::vertical().id_salt("upload_left_out").max_height(HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
            for (why, names) in by_reason(self.refused.iter().map(|l| (l.why.clone(), l.path()))) {
                note(ui, format!("Left out ({why}): {}", names.join(", ")), house::ERROR);
            }
        });
    }
}

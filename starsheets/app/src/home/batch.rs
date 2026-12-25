//! Many files as one job (card 189 slice 5): Move to bin on more than [`BATCH_FROM`] files sends ONE
//! request (`POST api/files/batch`); the server works through them in the background and this
//! file follows it (`GET api/files/batch/<job>` about once a second) on the shared job bar
//! (`starbase_design::ui::job_bar`, bottom-left of the page). The list is read again ONCE, at the
//! end (the count in the top row stays as it was until then). One Ctrl+Z / Undo puts back
//! everything that went (one `Step::Batch`, sent as one restore job). Cancel half-way keeps what is
//! done (with Undo). Refused items are listed with the reason. After a page reload a running job's
//! bar comes back from `GET api/files/batch`.

use super::*;
use starbase_design::ui::{JobKind, JobState};

/// More files than this go as one batch job.
pub(super) const BATCH_FROM: usize = 20;
/// How often a running job is asked how far it got.
const POLL_EVERY: f64 = 1.0;

/// What a batch request's answer is for.
pub(super) enum BatchAsk {
    Started,
    Status,
    /// The caller's jobs, after a page load.
    Mine,
    Cancel,
}

/// The job the bar follows.
#[derive(Clone, Debug, Default)]
pub(super) struct Job {
    /// The server's job id ("" until the start request is answered).
    pub id: String,
    /// "bin", "move" or "restore".
    pub op: String,
    /// A move's target folder, as the bar names it.
    pub place: String,
    /// What an Undo of a move sends back: the server's `undo` item per moved file.
    pub back_move: Vec<Json>,
    pub total: usize,
    pub done: usize,
    pub moved: usize,
    /// "running", "done", "cancelled", "failed".
    pub state: String,
    /// (name, why) of refused items.
    pub refused: Vec<(String, String)>,
    /// What an Undo sends back: (name in the Bin, where it was), own Bin only.
    pub back: Vec<(String, String)>,
    pub photos: bool,
    pub reloaded: bool,
    /// File id → name, for listing refused items.
    pub names: HashMap<String, String>,
    pub polling: bool,
    pub next_poll: f64,
    /// When the finished bar goes.
    pub until: f64,
    /// Ended: the undo step is recorded and the list read again.
    pub settled: bool,
    pub cancelling: bool,
}

/// Home's state for the many-file job (card 348 H3b).
#[derive(Default)]
pub(super) struct Batches {
    /// The job on the job bar.
    pub(super) job: Option<Job>,
    /// Asked the server for a job left running (page reload) once.
    pub(super) checked: bool,
}

impl Job {
    fn kind(&self) -> JobKind {
        match self.op.as_str() {
            "restore" => JobKind::Restore,
            "move" => JobKind::Move(self.place.clone()),
            _ => JobKind::Bin,
        }
    }
    fn job_state(&self) -> JobState {
        match self.state.as_str() {
            "running" | "" => JobState::Running,
            "cancelled" => JobState::Cancelled,
            _ => JobState::Finished,
        }
    }
    /// The shared bar's words for this job.
    pub(super) fn bar(&self) -> starbase_design::ui::JobBar {
        let (noun, app) = if self.photos { ("pictures", "Photos") } else { ("items", "Drive") };
        let mut bar = starbase_design::ui::job_words(
            &self.kind(),
            self.job_state(),
            self.total,
            self.done,
            self.moved,
            &self.refused,
            noun,
            app,
            self.reloaded,
        );
        if self.cancelling && bar.state == JobState::Running {
            bar.action = None;
        }
        if self.back.is_empty() && self.back_move.is_empty() && bar.action.as_deref() == Some("Undo") {
            bar.action = None;
        }
        bar
    }

    /// Takes in a status answer (`GET api/files/batch/<job>`); `mine` is the caller's own space
    /// (only items from it can be put back by Undo).
    pub(super) fn update(&mut self, v: &Json, mine: &str) {
        self.id = v["job"].as_str().unwrap_or(&self.id).to_string();
        self.op = v["op"].as_str().unwrap_or(&self.op).to_string();
        self.state = v["state"].as_str().unwrap_or("running").to_string();
        self.total = v["total"].as_u64().map_or(self.total, |n| n as usize);
        self.done = v["done"].as_u64().unwrap_or(0) as usize;
        let results = v["results"].as_array().cloned().unwrap_or_default();
        // The server's count: a job read long after its end has only counts, no items (card 271).
        self.moved = v["moved"].as_u64().map_or(results.len(), |n| n as usize);
        self.back = results
            .iter()
            .filter(|r| self.op == "bin" && r["space"].as_str().unwrap_or("") == mine)
            .filter_map(|r| Some((r["bin"].as_str()?.to_string(), r["original"].as_str()?.to_string())))
            .collect();
        self.back_move =
            if self.op == "move" { results.iter().filter(|r| r["undo"].is_object()).map(|r| r["undo"].clone()).collect() } else { Vec::new() };
        let key = if self.op == "restore" { "bin" } else { "id" };
        self.refused = v["failed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let id = f[key].as_str()?;
                let name = self.names.get(id).cloned().unwrap_or_else(|| name_of(id).to_string());
                Some((name, f["why"].as_str().unwrap_or("").to_string()))
            })
            .collect();
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn snapshot(&self) -> Json {
        serde_json::json!({"id": self.id, "op": self.op, "state": self.state, "total": self.total, "done": self.done,
            "moved": self.moved, "place": self.place, "undoMoves": self.back_move.len(), "refused": self.refused.len(), "undo": self.back.len(), "reloaded": self.reloaded, "cancelling": self.cancelling,
            "bar": self.bar().title})
    }
}

/// The body that starts a Bin job.
pub(super) fn bin_body(ids: &[String]) -> Vec<u8> {
    serde_json::json!({"op": "bin", "ids": ids}).to_string().into_bytes()
}

/// The body that moves `ids` into `folder` as one job.
pub(super) fn move_body(ids: &[String], folder: &str) -> Vec<u8> {
    serde_json::json!({"op": "move", "folder": folder, "ids": ids}).to_string().into_bytes()
}

/// The body that sends moved files back: the server's `undo` items.
pub(super) fn unmove_body(items: &[Json]) -> Vec<u8> {
    serde_json::json!({"op": "move", "items": items}).to_string().into_bytes()
}

/// The body that puts `items` (name in the Bin, where it was) back as one job.
pub(super) fn restore_body(items: &[(String, String)]) -> Vec<u8> {
    let items: Vec<Json> = items.iter().map(|(b, o)| serde_json::json!({"bin": b, "original": o})).collect();
    serde_json::json!({"op": "restore", "items": items}).to_string().into_bytes()
}

impl Home {
    fn my_space(&self) -> String {
        if self.accounts { self.space.clone() } else { String::new() }
    }

    fn batch_call(&self, ctx: &egui::Context, method: Method, url: String, body: Option<Vec<u8>>, ask: BatchAsk) {
        call_any(&self.store, &self.inbox, ctx, method, url, body, move |r| {
            Reply::Batch(ask, r.map(|b| serde_json::from_slice(&b).unwrap_or_default()).map_err(|e| e.1))
        });
    }

    /// Move to bin on many files: one job.
    pub(super) fn bin_as_job(&mut self, ctx: &egui::Context, ids: Vec<String>) {
        let names = ids.iter().filter_map(|id| Some((id.clone(), self.file(id)?.name.clone()))).collect();
        self.batch.job =
            Some(Job { op: "bin".into(), total: ids.len(), state: "running".into(), photos: self.photos.on, names, ..Default::default() });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(bin_body(&ids)), BatchAsk::Started);
        self.selected.clear();
    }

    /// Move on many files: one job.
    pub(super) fn move_as_job(&mut self, ctx: &egui::Context, ids: Vec<String>, folder: &str) {
        let names = ids.iter().filter_map(|id| Some((id.clone(), self.file(id)?.name.clone()))).collect();
        let place = self.folder_label(folder);
        self.batch.job =
            Some(Job { op: "move".into(), place, total: ids.len(), state: "running".into(), photos: self.photos.on, names, ..Default::default() });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(move_body(&ids, folder)), BatchAsk::Started);
        self.selected.clear();
    }

    /// Undo of a big Move: one move job back, followed on the same bar.
    pub(super) fn unmove_as_job(&mut self, ctx: &egui::Context, items: Vec<Json>) {
        let place = items.first().and_then(|i| i["folder"].as_str()).map(|f| self.folder_label(f)).unwrap_or_default();
        self.batch.job =
            Some(Job { op: "move".into(), place, total: items.len(), state: "running".into(), photos: self.photos.on, ..Default::default() });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(unmove_body(&items)), BatchAsk::Started);
    }

    /// Undo of a big Bin: one restore job, followed on the same bar.
    pub(super) fn restore_as_job(&mut self, ctx: &egui::Context, items: Vec<(String, String)>) {
        let names = items.iter().map(|(b, o)| (b.clone(), name_of(o).to_string())).collect();
        self.batch.job =
            Some(Job { op: "restore".into(), total: items.len(), state: "running".into(), photos: self.photos.on, names, ..Default::default() });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(restore_body(&items)), BatchAsk::Started);
    }

    /// A batch answer.
    pub(super) fn batch_reply(&mut self, ctx: &egui::Context, ask: BatchAsk, r: Result<Json, String>) {
        let now = ctx.input(|i| i.time);
        let mine = self.my_space();
        match (ask, r) {
            (BatchAsk::Started, Ok(v)) => {
                if let Some(j) = self.batch.job.as_mut() {
                    j.id = v["job"].as_str().unwrap_or("").to_string();
                    j.next_poll = now + POLL_EVERY / 2.0;
                    // Cancel clicked before the server named the job: send it now.
                    if j.cancelling && !j.id.is_empty() {
                        let url = format!("api/files/batch/{}/cancel", j.id);
                        self.batch_call(ctx, Method::Post, url, None, BatchAsk::Cancel);
                    }
                }
            }
            (BatchAsk::Started, Err(e)) => {
                self.batch.job = None;
                self.error = Some(e);
                // Nothing was binned: a person's page shows its pictures again.
                self.photos.person_files_changed(ctx, &self.store, false);
            }
            (BatchAsk::Status, Ok(v)) => {
                if let Some(j) = self.batch.job.as_mut().filter(|j| v["job"].as_str() == Some(j.id.as_str())) {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY;
                    j.update(&v, &mine);
                }
            }
            (BatchAsk::Status, Err(_)) => {
                if let Some(j) = self.batch.job.as_mut() {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY * 3.0;
                }
            }
            (BatchAsk::Mine, Ok(v)) => {
                if self.batch.job.is_none()
                    && let Some(r) = v.as_array().into_iter().flatten().find(|r| r["state"] == "running")
                {
                    let mut j = Job { reloaded: true, photos: self.photos.on, next_poll: now + POLL_EVERY, ..Default::default() };
                    j.update(r, &mine);
                    self.batch.job = Some(j);
                }
            }
            (BatchAsk::Cancel, Err(e)) => self.error = Some(e),
            _ => {}
        }
    }

    /// Draws the job bar (if a job is on) at the bottom-left of `page` (the main content), polls
    /// the server while it runs, and settles it once when it ends.
    pub(super) fn job_ui(&mut self, ctx: &egui::Context, page: egui::Rect) {
        let now = ctx.input(|i| i.time);
        if !self.batch.checked {
            self.batch.checked = true;
            self.batch_call(ctx, Method::Get, "api/files/batch".into(), None, BatchAsk::Mine);
        }
        let Some(job) = self.batch.job.as_mut() else { return };
        let running = job.job_state() == JobState::Running;
        if running && !job.id.is_empty() && !job.polling && now >= job.next_poll {
            job.polling = true;
            let url = format!("api/files/batch/{}", job.id);
            self.batch_call(ctx, Method::Get, url, None, BatchAsk::Status);
            return;
        }
        if !running && !job.settled {
            job.settled = true;
            // As long as the shared Undo toast (Message: 8 s with an action, kept while hovered).
            job.until = starbase_design::ui::Message::new(now, "job-bar", "", Some("Undo")).until;
            let (back, back_move, label) = (job.back.clone(), job.back_move.clone(), job.bar().title);
            if !back.is_empty() {
                self.undo.record(label.clone(), vec![undo::Step::Batch { items: back }]);
            }
            if !back_move.is_empty() {
                self.undo.record(label, vec![undo::Step::BatchMove { items: back_move }]);
            }
            self.refresh(ctx);
            self.reload_access(ctx);
            if let Some(f) = self.photos.folder.clone().filter(|_| self.photos.on) {
                self.photos.relist_until = now + photos::PASTE_RELIST_FOR;
                // The job is done on the server: the months are asked again in full (see `Months::gone`).
                self.photos.months.fresh = true;
                if !self.photos.person_files_changed(ctx, &self.store, true) {
                    self.photos.list(ctx, &self.store, &f);
                }
            }
        }
        let Some(job) = self.batch.job.as_mut() else { return };
        let bar = job.bar();
        let width = starbase_design::ui::job_bar_width(page.width());
        let at = egui::pos2(
            page.left() + starbase_design::ui::job_bar::JOB_BAR_INSET,
            ctx.content_rect().bottom() - starbase_design::ui::message_bar::MESSAGE_BAR_MARGIN,
        );
        let out = starbase_design::ui::job_bar(ctx, at, width, &bar);
        if let Some(r) = out.bar {
            house::target(ctx, "job-bar", r);
            let hovered = ctx.pointer_hover_pos().is_some_and(|p| r.contains(p));
            if hovered && job.settled {
                job.until = job.until.max(now + 1.0);
            }
        }
        if let Some(r) = out.action {
            house::target(ctx, if bar.state == JobState::Running { "job-bar:cancel" } else { "job-bar:undo" }, r);
        }
        if out.action_clicked {
            if bar.state == JobState::Running {
                job.cancelling = true;
                // No id yet (the start request is still out): the Started answer sends it.
                if !job.id.is_empty() {
                    let url = format!("api/files/batch/{}/cancel", job.id);
                    self.batch_call(ctx, Method::Post, url, None, BatchAsk::Cancel);
                }
            } else {
                self.batch.job = None;
                self.undo(ctx);
            }
            return;
        }
        if job.settled && now >= job.until {
            self.batch.job = None;
        } else if job.settled {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_answer_fills_the_bar_and_the_undo() {
        let mut j =
            Job { op: "bin".into(), total: 4, names: HashMap::from([("f3".to_string(), "Receipts 2026.pdf".to_string())]), ..Default::default() };
        let v = serde_json::json!({"job": "ab12", "op": "bin", "state": "running", "total": 4, "done": 2,
            "results": [{"id": "f1", "bin": "a.jpg", "original": "me/A/a.jpg", "space": "me"}],
            "failed": [{"id": "f3", "why": "You can only view that."}]});
        j.update(&v, "me");
        assert_eq!((j.id.as_str(), j.done, j.moved), ("ab12", 2, 1));
        assert_eq!(j.bar().title, "Moving 2 of 4 to the Bin");
        let v = serde_json::json!({"job": "ab12", "op": "bin", "state": "done", "total": 4, "done": 4,
            "results": [{"id": "f1", "bin": "a.jpg", "original": "me/A/a.jpg", "space": "me"},
                        {"id": "f2", "bin": "b.jpg", "original": "ann/b.jpg", "space": "ann"},
                        {"id": "f4", "bin": "c.jpg", "original": "me/A/c.jpg", "space": "me"}],
            "failed": [{"id": "f3", "why": "You can only view that."}]});
        j.update(&v, "me");
        let bar = j.bar();
        assert_eq!(bar.title, "3 items moved to the Bin");
        assert_eq!(bar.detail.as_deref(), Some("1 couldn't be moved: you can only view it"));
        assert_eq!(bar.refused, vec![("Receipts 2026.pdf".to_string(), "You can only view it".to_string())]);
        // Someone else's file went to their own Bin: no Undo for it.
        assert_eq!(j.back, vec![("a.jpg".to_string(), "me/A/a.jpg".to_string()), ("c.jpg".to_string(), "me/A/c.jpg".to_string())]);
        assert_eq!(bar.action.as_deref(), Some("Undo"));
    }

    #[test]
    fn cancel_keeps_what_is_done_and_bodies_are_one_request() {
        let mut j = Job { op: "bin".into(), ..Default::default() };
        j.update(&serde_json::json!({"job": "x", "op": "bin", "state": "cancelled", "total": 30, "done": 10,
            "results": (0..10).map(|i| serde_json::json!({"bin": format!("{i}.jpg"), "original": format!("me/{i}.jpg"), "space": ""})).collect::<Vec<_>>()}), "");
        let bar = j.bar();
        assert_eq!(bar.detail.as_deref(), Some("10 items are in the Bin. 20 stayed where they were."));
        assert_eq!((bar.action.as_deref(), j.back.len()), (Some("Undo"), 10));
        assert_eq!(bin_body(&["a".into(), "b".into()]), br#"{"ids":["a","b"],"op":"bin"}"#.to_vec());
        assert_eq!(
            restore_body(&[("a.jpg".into(), "me/a.jpg".into())]),
            br#"{"items":[{"bin":"a.jpg","original":"me/a.jpg"}],"op":"restore"}"#.to_vec()
        );
    }

    #[test]
    fn a_job_read_after_the_servers_slim_offers_no_undo_but_keeps_its_counts() {
        // Card 271: a tab that first reads a closed job after the server slimmed it (counts and
        // refused items only) shows the right numbers and no Undo: never a partial one.
        let mut j = Job { op: "bin".into(), ..Default::default() };
        j.update(
            &serde_json::json!({"job": "j1", "op": "bin", "state": "done", "total": 6000, "done": 6000, "binned": 5999,
                "moved": 5999, "results": [], "failed": [{"id": "f3", "why": "You can only view that."}]}),
            "me",
        );
        let bar = j.bar();
        assert_eq!((j.moved, j.refused.len(), bar.action.as_deref()), (5999, 1, None));
    }

    #[test]
    fn a_move_job_names_the_folder_and_keeps_the_servers_undo_items() {
        let mut j = Job { op: "move".into(), place: "Recipes".into(), ..Default::default() };
        j.update(
            &serde_json::json!({"job": "m1", "op": "move", "state": "done", "total": 2, "done": 2,
            "results": [{"id": "a", "path": "me/Recipes/a.txt", "undo": {"id": "a", "folder": "me", "from": "me/Recipes/a.txt", "as": "a.txt"}},
                        {"id": "b", "path": "me/Recipes/b.txt", "undo": {"id": "b", "folder": "me", "from": "me/Recipes/b.txt", "as": "b.txt"}}]}),
            "me",
        );
        assert_eq!(j.bar().title, "2 items moved to Recipes");
        assert_eq!((j.back_move.len(), j.bar().action.as_deref()), (2, Some("Undo")));
        assert_eq!(unmove_body(&j.back_move)[..16], br#"{"items":[{"as":"#[..16]);
        assert_eq!(move_body(&["a".into()], "me/R"), br#"{"folder":"me/R","ids":["a"],"op":"move"}"#.to_vec());
    }
}

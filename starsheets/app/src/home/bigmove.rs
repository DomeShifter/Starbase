//! A big move or copy between server folders as a job (card 177 slice 1, mockup card177-b): the
//! server answers `{"moving": true, "job": <id>}` and works on in the background; this file follows
//! the job (`GET api/transfers/<job>` about once a second) on the shared job bar (bottom-left,
//! `starbase_design::ui::job_bar`), offers Cancel while it runs and Undo when it is done (Undo is
//! the same move the other way, so it is a job too, "Putting Big back"), and says why in the house
//! message bar when it failed. After a page reload the running job's bar comes back from
//! `GET api/transfers`.
//! TODO(card 177 slice 2): the other person's "being moved" tag, the greyed source row and the
//! queue ("Waiting to move" for the whole server) need the server to report them to other people.

use super::*;
use starbase_design::ui::{BigKind, JobState};

const POLL_EVERY: f64 = 1.0;

/// What a start (or Undo) request that came back `moving` is about.
#[derive(Clone, Debug, Default)]
pub(super) struct BigStart {
    pub kind: BigKind,
    pub name: String,
    /// Where it is going, as the bar names the folder.
    pub to: String,
    /// Path before and after (for the Undo step).
    pub was: String,
    pub now: String,
    pub is_dir: bool,
    /// The file's id, or the folder's ("" if not known).
    pub file_id: String,
    /// The request, for Try again.
    pub url: String,
    /// The action (undo.rs) this move is part of: open until the job ends, so that an Undo pressed
    /// meanwhile waits for it (card 539). None: an Undo, or a job begun on another page.
    pub group: Option<u64>,
}

impl BigStart {
    /// The server says under which path it goes there: another name when that one was taken.
    fn landed_at(&mut self, v: &Json) {
        if let Some(p) = v["path"].as_str().filter(|p| !p.is_empty()) {
            self.now = p.to_string();
        }
    }
    /// What undoes this move.
    fn step(&self) -> undo::Step {
        if self.is_dir {
            undo::Step::Folder { id: self.file_id.clone(), was: self.was.clone(), now: self.now.clone() }
        } else {
            undo::Step::File { id: self.file_id.clone(), was: self.was.clone(), now: self.now.clone() }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct BigJob {
    pub start: BigStart,
    pub id: String,
    /// "waiting", "counting", "copying", "finishing", "done", "failed", "cancelled".
    pub phase: String,
    pub bytes: u64,
    pub done: u64,
    pub message: String,
    /// The person's own locked pictures a copy left out.
    pub left_out: u64,
    #[allow(dead_code)] // read by the test snapshot only
    pub reloaded: bool,
    pub polling: bool,
    pub next_poll: f64,
    pub settled: bool,
    pub until: f64,
    pub cancelling: bool,
}

impl BigJob {
    fn running(&self) -> bool {
        !matches!(self.phase.as_str(), "done" | "failed" | "cancelled")
    }
    /// This move's line on the combined card.
    fn row(&self) -> starbase_design::ui::JobRow {
        let s = &self.start;
        starbase_design::ui::big_row_words(s.kind, &self.phase, &s.name, &s.to, self.bytes, self.done, self.cancelling)
    }
    fn bar(&self) -> starbase_design::ui::JobBar {
        let s = &self.start;
        let mut bar = starbase_design::ui::big_move_words(s.kind, &self.phase, &s.name, &s.to, self.bytes, self.done);
        if self.cancelling && bar.state == JobState::Running {
            bar.action = None;
        }
        // Not this page's move: nothing here knows how to undo it.
        if s.group.is_none() && bar.action.as_deref() == Some("Undo") {
            bar.action = None;
        }
        if self.phase == "done" && self.left_out > 0 {
            bar.detail = Some(undo::left_out_words(self.left_out));
        }
        bar
    }
    fn update(&mut self, v: &Json) {
        self.id = v["job"].as_str().unwrap_or(&self.id).to_string();
        self.phase = v["state"].as_str().unwrap_or("waiting").to_string();
        self.bytes = v["bytes"].as_u64().unwrap_or(0);
        self.done = v["done"].as_u64().unwrap_or(0);
        self.message = v["message"].as_str().unwrap_or("").to_string();
        self.left_out = v["locked_left"].as_u64().unwrap_or(0);
        self.start.landed_at(v);
    }
    #[allow(dead_code)] // the wasm test hook calls it
    pub(super) fn snapshot(&self) -> Json {
        serde_json::json!({"id": self.id, "phase": self.phase, "bytes": self.bytes, "done": self.done, "kind": format!("{:?}", self.start.kind),
            "name": self.start.name, "to": self.start.to, "reloaded": self.reloaded, "cancelling": self.cancelling, "bar": self.bar().title,
            "detail": self.bar().detail, "message": self.message})
    }
}

/// Home's state for big moves (card 348 H3a).
#[derive(Default)]
pub(super) struct BigMoves {
    /// The moves and copies followed on the job bar.
    pub(super) jobs: Vec<BigJob>,
    /// Asked the server for jobs left running (page reload) once.
    pub(super) checked: bool,
    /// The failure note, and the move that "Try again" sends again.
    pub(super) message: Option<(starbase_design::ui::Message, BigStart)>,
}

/// An answer about the big move.
pub(super) enum BigAsk {
    Status,
    /// The server no longer knows this job.
    Gone(String),
    Mine,
    Cancel,
}

impl Home {
    fn big_call(&self, ctx: &egui::Context, method: Method, url: String, ask: BigAsk) {
        call_any(&self.store, &self.inbox, ctx, method, url, None, move |r| {
            Reply::Big(ask, r.map(|b| serde_json::from_slice(&b).unwrap_or_default()).map_err(|e| e.1))
        });
    }

    /// The server took a Move/Copy as a job (`v` is its answer): follow it on the bar.
    pub(super) fn big_started(&mut self, ctx: &egui::Context, mut start: BigStart, v: &Json) {
        start.landed_at(v);
        let now = ctx.input(|i| i.time);
        self.big.message = None;
        // A finished move's "Undo" card gives way to the new one.
        self.big.jobs.retain(BigJob::running);
        self.big.jobs.push(BigJob {
            start,
            id: v["job"].as_str().unwrap_or("").to_string(),
            phase: "waiting".into(),
            next_poll: now + POLL_EVERY / 2.0,
            ..Default::default()
        });
    }

    pub(super) fn big_reply(&mut self, ctx: &egui::Context, ask: BigAsk, r: Result<Json, String>) {
        let now = ctx.input(|i| i.time);
        match (ask, r) {
            (BigAsk::Status, Ok(v)) => {
                if let Some(j) = self.big.jobs.iter_mut().find(|j| v["job"].as_str() == Some(j.id.as_str())) {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY;
                    j.update(&v);
                }
            }
            (BigAsk::Gone(id), _) => {
                if let Some(k) = self.big.jobs.iter().position(|j| j.id == id && j.running()) {
                    let s = self.big.jobs.remove(k).start;
                    if let Some(g) = s.group {
                        self.undo.cannot(g, "Look in both folders to see where it is.".into());
                        self.undo.answered(g, None, now);
                    }
                    self.error = Some(format!("The server no longer knows how moving {} ended. Look in both folders to see where it is.", s.name));
                    self.refresh(ctx);
                }
            }
            (BigAsk::Status, Err(_)) => {
                // Whose answer failed isn't known: every job asks again a little later.
                for j in self.big.jobs.iter_mut().filter(|j| j.polling) {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY * 3.0;
                }
            }
            (BigAsk::Mine, Ok(v)) => {
                let running: Vec<&Json> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|r| {
                        matches!(r["kind"].as_str(), Some("move" | "copy")) && !matches!(r["state"].as_str(), Some("done" | "failed" | "cancelled"))
                    })
                    .collect();
                for r in running {
                    if r["job"].as_str().is_some_and(|id| self.big.jobs.iter().any(|j| j.id == id)) {
                        continue;
                    }
                    let kind = if r["kind"] == "copy" { BigKind::Copy } else { BigKind::Move };
                    let to = self.folder_label(r["to"].as_str().unwrap_or(""));
                    let start = BigStart { kind, name: r["name"].as_str().unwrap_or("").to_string(), to, ..Default::default() };
                    let mut j = BigJob { start, reloaded: true, next_poll: now + POLL_EVERY, ..Default::default() };
                    j.update(r);
                    self.big.jobs.push(j);
                }
            }
            (BigAsk::Cancel, Err(e)) => self.error = Some(e),
            _ => {}
        }
    }

    /// Draws the bar (bottom-left of `page`), polls while they run, and settles each once it ends:
    /// done = the Undo step is recorded and the list read again; failed = the house message bar.
    /// One move: its own bar. Two or more running: ONE card with a line per move (card 177 B4).
    pub(super) fn big_ui(&mut self, ctx: &egui::Context, page: egui::Rect) {
        let now = ctx.input(|i| i.time);
        if !self.big.checked {
            self.big.checked = true;
            self.big_call(ctx, Method::Get, "api/transfers".into(), BigAsk::Mine);
        }
        self.big_message_ui(ctx);
        for i in 0..self.big.jobs.len() {
            let job = &mut self.big.jobs[i];
            if job.running() && !job.id.is_empty() && !job.polling && now >= job.next_poll {
                job.polling = true;
                let url = format!("api/transfers/{}", job.id);
                let id = job.id.clone();
                call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| match r {
                    Err((404, e)) => Reply::Big(BigAsk::Gone(id), Err(e)),
                    r => Reply::Big(BigAsk::Status, r.map(|b| serde_json::from_slice(&b).unwrap_or_default()).map_err(|e| e.1)),
                });
            }
        }
        let (mut ended, mut ok) = (false, false);
        for job in self.big.jobs.iter_mut().filter(|j| !j.running() && !j.settled) {
            job.settled = true;
            job.until = starbase_design::ui::Message::new(now, "big-move", "", Some("Undo")).until;
            let s = job.start.clone();
            if let Some(g) = s.group {
                self.undo.answered(g, (job.phase == "done" && !s.was.is_empty()).then(|| s.step()), now);
            }
            if job.phase == "done" {
                self.undo.say_left_out(job.left_out);
            }
            if job.phase == "failed" {
                let (text, retry) = starbase_design::ui::big_move_failure(s.kind, &s.name, &s.to, &job.message, job.bytes);
                // "Try again" sends a move.
                let retry = retry && s.kind != BigKind::Copy;
                let until = starbase_design::ui::Message::new(now, "big-move", &text, retry.then_some("Try again")).until;
                self.big.message = Some((
                    starbase_design::ui::Message { second: None, text, action: retry.then(|| "Try again".to_string()), owner: "drive".into(), until },
                    s.clone(),
                ));
                job.phase = "gone".into();
                ended = true;
                continue;
            }
            ended = true;
            ok = true;
        }
        self.big.jobs.retain(|j| j.phase != "gone");
        if ended {
            self.refresh(ctx);
            if ok {
                self.reload_access(ctx);
            }
        }
        let running: Vec<usize> = (0..self.big.jobs.len()).filter(|&i| self.big.jobs[i].running()).collect();
        // What is on the card: the running moves together, or one job (the running one, else the
        // latest that ended, which keeps its done/Undo words for a while).
        let shown = running.first().copied().or(self.big.jobs.len().checked_sub(1));
        let Some(shown) = shown else { return };
        let bar = if running.len() >= 2 {
            let rows = running.iter().map(|&i| self.big.jobs[i].row()).collect();
            starbase_design::ui::big_moves_bar(rows, running.iter().all(|&i| self.big.jobs[i].start.kind == BigKind::Copy))
        } else {
            self.big.jobs[shown].bar()
        };
        let width = starbase_design::ui::job_bar_width(page.width());
        let at = egui::pos2(
            page.left() + starbase_design::ui::job_bar::JOB_BAR_INSET,
            ctx.content_rect().bottom() - starbase_design::ui::message_bar::MESSAGE_BAR_MARGIN,
        );
        let out = starbase_design::ui::job_bar(ctx, at, width, &bar);
        if let Some(r) = out.bar {
            house::target(ctx, "bigmove-bar", r);
            if ctx.pointer_hover_pos().is_some_and(|p| r.contains(p)) && self.big.jobs[shown].settled {
                self.big.jobs[shown].until = self.big.jobs[shown].until.max(now + 1.0);
            }
        }
        for (n, r) in &out.row_actions {
            house::target(ctx, &format!("bigmove-bar:cancel{n}"), *r);
        }
        if let Some(n) = out.row_clicked.filter(|&n| n < running.len()) {
            let job = &mut self.big.jobs[running[n]];
            job.cancelling = true;
            let url = format!("api/transfers/{}/cancel", job.id);
            self.big_call(ctx, Method::Post, url, BigAsk::Cancel);
            return;
        }
        if let Some(r) = out.action {
            house::target(ctx, if bar.state == JobState::Running { "bigmove-bar:cancel" } else { "bigmove-bar:undo" }, r);
        }
        if out.action_clicked {
            if bar.state == JobState::Running {
                let job = &mut self.big.jobs[shown];
                job.cancelling = true;
                let url = format!("api/transfers/{}/cancel", job.id);
                self.big_call(ctx, Method::Post, url, BigAsk::Cancel);
            } else {
                let which = self.big.jobs[shown].start.group;
                self.big.jobs.clear();
                self.undo_one(ctx, which);
            }
            return;
        }
        if running.is_empty() {
            if self.big.jobs[shown].settled && now >= self.big.jobs[shown].until {
                self.big.jobs.clear();
            } else if self.big.jobs[shown].settled {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        } else if running.len() == 1 {
            // Moves that ended while one still runs have nothing to show any more.
            self.big.jobs.retain(BigJob::running);
        }
    }

    /// The failure note (house message bar): "Try again" sends the same move again.
    fn big_message_ui(&mut self, ctx: &egui::Context) {
        let Some((m, start)) = self.big.message.take() else { return };
        let mut msg = Some(m);
        let out = starbase_design::ui::message_bar(ctx, crate::theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            let group = self.undo.start(format!("{} moved to {}", start.name, start.to), 1, true);
            let mut start = BigStart { kind: BigKind::Move, group: Some(group), ..start };
            let url = start.url.clone();
            call_any(&self.store, &self.inbox, ctx, Method::Post, url, None, move |r| match r {
                Ok(b) => match serde_json::from_slice::<Json>(&b).unwrap_or_default() {
                    v if v["moving"] == true => Reply::Moving(start, v),
                    v => {
                        // A folder's answer has its path, a file's only its name.
                        if let Some(n) = v["name"].as_str() {
                            start.now = join(parent_of(&start.now), n);
                        }
                        start.landed_at(&v);
                        Reply::Did(group, Ok(Some(start.step())))
                    }
                },
                Err(e) => Reply::did(group, Err(e), "in both folders"),
            });
        } else if !out.closed && msg.is_some() {
            self.big.message = msg.map(|m| (m, start));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_answer_drives_the_bar_and_a_reload_is_still_running() {
        let mut j = BigJob {
            start: BigStart { name: "Big".into(), to: "Games".into(), ..Default::default() },
            phase: "waiting".into(),
            ..Default::default()
        };
        j.update(&serde_json::json!({"job": "a1", "state": "counting", "bytes": 0, "done": 0}));
        assert!(j.running());
        assert_eq!(j.bar().detail.as_deref(), Some("Counting\u{2026}"));
        j.update(&serde_json::json!({"job": "a1", "state": "copying", "bytes": 5_200_000_000u64, "done": 2_100_000_000u64}));
        assert_eq!(j.bar().detail.as_deref(), Some("Moving\u{2026} 2.1 of 5.2 GB. This can take a while."));
        j.update(&serde_json::json!({"job": "a1", "state": "failed", "message": "Big keeps changing, so it wasn't moved."}));
        assert!(!j.running());
        assert_eq!(j.snapshot()["phase"], "failed");
    }

    fn job(id: &str, name: &str, to: &str, phase: &str, bytes: u64, done: u64) -> BigJob {
        BigJob {
            start: BigStart { name: name.into(), to: to.into(), group: Some(1), ..Default::default() },
            id: id.into(),
            phase: phase.into(),
            bytes,
            done,
            next_poll: f64::MAX,
            ..Default::default()
        }
    }

    fn drive_with(jobs: Vec<BigJob>) -> egui_kittest::Harness<'static, Home> {
        let mut home = Home { view: Some(View::Mine("ada".into())), big: BigMoves { jobs, checked: true, message: None }, ..Default::default() };
        home.vo.size = 0;
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        crate::theme::install(&h.ctx);
        h.run();
        h
    }

    fn server_says(h: &mut egui_kittest::Harness<'static, Home>, id: &str, state: &str) {
        let ctx = h.ctx.clone();
        h.state_mut().big_reply(&ctx, BigAsk::Status, Ok(serde_json::json!({"job": id, "state": state})));
    }

    fn three() -> Vec<BigJob> {
        vec![
            job("a", "Big", "Games", "copying", 5_200_000_000, 2_100_000_000),
            job("b", "Photos 2024", "Taxes", "copying", 1_100_000_000, 400_000_000),
            job("c", "Trip notes", "Games", "waiting", 0, 0),
        ]
    }

    /// Card 177 B4 (mockup picture 4): two moving + one waiting = ONE card, "Moving 3 items", one
    /// line each (name, progress or "Waiting to move"), each with its own Cancel.
    #[test]
    fn kittest_three_moves_make_one_card_with_three_lines() {
        use egui_kittest::kittest::Queryable;
        let h = drive_with(three());
        h.get_by_label("Moving 3 items");
        h.get_by_label("2 moves run at a time. The next one starts when one ends.");
        for l in ["Big to Games", "2.1 of 5.2 GB", "Photos 2024 to Taxes", "400 MB of 1.1 GB", "Trip notes to Games", "Waiting to move"] {
            h.get_by_label(l);
        }
        assert_eq!(h.query_all_by_label("Cancel").count(), 3, "a Cancel on each line");
        assert!(h.query_by_label("Moving Big to Games").is_none(), "not three separate cards");
    }

    /// Cancelling one line asks the server for that job only; when the server says it is cancelled
    /// the card keeps the other two.
    #[test]
    fn kittest_cancelling_one_line_leaves_two() {
        use egui_kittest::kittest::Queryable;
        let mut h = drive_with(three());
        h.query_all_by_label("Cancel").nth(1).unwrap().click();
        h.run();
        assert!(h.state().big.jobs[1].cancelling && !h.state().big.jobs[0].cancelling && !h.state().big.jobs[2].cancelling);
        h.get_by_label("Cancelling\u{2026}");
        server_says(&mut h, "b", "cancelled");
        h.run();
        h.get_by_label("Moving 2 items");
        assert_eq!(h.query_all_by_label("Cancel").count(), 2);
        assert!(h.query_by_label("Photos 2024 to Taxes").is_none());
        h.get_by_label("Big to Games");
        h.get_by_label("Trip notes to Games");
    }

    /// When everything has finished the card is the single-move done card with Undo, as before.
    #[test]
    fn kittest_when_all_finish_the_card_says_done_with_undo() {
        use egui_kittest::kittest::Queryable;
        let mut h = drive_with(three());
        for id in ["a", "b", "c"] {
            server_says(&mut h, id, "done");
        }
        // The finished card repaints itself after 300 ms until it fades, so `run` (max 4 steps) can
        // fail depending on prefetch/localstore repaints; run a fixed number of steps instead.
        h.run_steps(8);
        assert!(h.query_by_label("Moving 3 items").is_none());
        assert_eq!(h.query_all_by_label("Undo").count(), 1);
        h.get_by_label_contains("moved to");
    }

    /// Card 539: this page doesn't know where a move begun before a reload came from, so it can't undo it. Its
    /// Undo used to undo whatever was done last on this page.
    #[test]
    fn kittest_card539_a_move_from_before_a_reload_offers_no_undo() {
        use egui_kittest::kittest::Queryable;
        let mut old = job("a", "Big", "Games", "copying", 5_200_000_000, 2_100_000_000);
        old.start.group = None;
        let mut h = drive_with(vec![old]);
        server_says(&mut h, "a", "done");
        h.run_steps(8);
        h.get_by_label_contains("moved to");
        assert!(h.query_by_label("Undo").is_none());
    }

    /// One move looks exactly as before: its own bar, no lines.
    #[test]
    fn kittest_a_single_move_is_the_plain_bar() {
        use egui_kittest::kittest::Queryable;
        let h = drive_with(vec![job("a", "Big", "Games", "copying", 5_200_000_000, 2_100_000_000)]);
        h.get_by_label("Moving Big to Games");
        h.get_by_label("Moving\u{2026} 2.1 of 5.2 GB. This can take a while.");
        assert_eq!(h.query_all_by_label("Cancel").count(), 1);
        assert!(h.query_by_label_contains("moves run at a time").is_none());
    }
}

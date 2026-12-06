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
    pub file_id: String,
    /// The request, for Try again.
    pub url: String,
    /// The Undo group this move was part of (finished when the server says it is a job).
    pub group: Option<u64>,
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
    fn bar(&self) -> starbase_design::ui::JobBar {
        let s = &self.start;
        let mut bar = starbase_design::ui::big_move_words(s.kind, &self.phase, &s.name, &s.to, self.bytes, self.done);
        if self.cancelling && bar.state == JobState::Running {
            bar.action = None;
        }
        bar
    }
    fn update(&mut self, v: &Json) {
        self.id = v["job"].as_str().unwrap_or(&self.id).to_string();
        self.phase = v["state"].as_str().unwrap_or("waiting").to_string();
        self.bytes = v["bytes"].as_u64().unwrap_or(0);
        self.done = v["done"].as_u64().unwrap_or(0);
        self.message = v["message"].as_str().unwrap_or("").to_string();
    }
    #[allow(dead_code)] // the wasm test hook calls it
    pub(super) fn snapshot(&self) -> Json {
        serde_json::json!({"id": self.id, "phase": self.phase, "bytes": self.bytes, "done": self.done, "kind": format!("{:?}", self.start.kind),
            "name": self.start.name, "to": self.start.to, "reloaded": self.reloaded, "cancelling": self.cancelling, "bar": self.bar().title,
            "detail": self.bar().detail, "message": self.message})
    }
}

/// An answer about the big move.
pub(super) enum BigAsk {
    Status,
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
    pub(super) fn big_started(&mut self, ctx: &egui::Context, start: BigStart, v: &Json) {
        let now = ctx.input(|i| i.time);
        self.big_message = None;
        self.big = Some(BigJob {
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
                if let Some(j) = self.big.as_mut().filter(|j| v["job"].as_str() == Some(j.id.as_str())) {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY;
                    j.update(&v);
                }
            }
            (BigAsk::Status, Err(_)) => {
                if let Some(j) = self.big.as_mut() {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY * 3.0;
                }
            }
            (BigAsk::Mine, Ok(v)) => {
                let running = v.as_array().into_iter().flatten().find(|r| {
                    matches!(r["kind"].as_str(), Some("move" | "copy")) && !matches!(r["state"].as_str(), Some("done" | "failed" | "cancelled"))
                });
                if let (None, Some(r)) = (&self.big, running) {
                    let kind = if r["kind"] == "copy" { BigKind::Copy } else { BigKind::Move };
                    let to = self.folder_label(r["to"].as_str().unwrap_or(""));
                    let start = BigStart { kind, name: r["name"].as_str().unwrap_or("").to_string(), to, ..Default::default() };
                    let mut j = BigJob { start, reloaded: true, next_poll: now + POLL_EVERY, ..Default::default() };
                    j.update(r);
                    self.big = Some(j);
                }
            }
            (BigAsk::Cancel, Err(e)) => self.error = Some(e),
            _ => {}
        }
    }

    /// Draws the bar (bottom-left of `page`), polls while it runs, and settles it once it ends:
    /// done = the Undo step is recorded and the list read again; failed = the house message bar.
    pub(super) fn big_ui(&mut self, ctx: &egui::Context, page: egui::Rect) {
        let now = ctx.input(|i| i.time);
        if !self.big_checked {
            self.big_checked = true;
            self.big_call(ctx, Method::Get, "api/transfers".into(), BigAsk::Mine);
        }
        self.big_message_ui(ctx);
        let Some(job) = self.big.as_mut() else { return };
        if job.running() && !job.id.is_empty() && !job.polling && now >= job.next_poll {
            job.polling = true;
            let url = format!("api/transfers/{}", job.id);
            self.big_call(ctx, Method::Get, url, BigAsk::Status);
            return;
        }
        if !job.running() && !job.settled {
            job.settled = true;
            job.until = starbase_design::ui::Message::new(now, "big-move", "", Some("Undo")).until;
            let s = job.start.clone();
            if job.phase == "failed" {
                let (text, retry) = starbase_design::ui::big_move_failure(s.kind, &s.name, &s.to, &job.message, job.bytes);
                let until = starbase_design::ui::Message::new(now, "big-move", &text, retry.then_some("Try again")).until;
                self.big_message = Some((
                    starbase_design::ui::Message { text, action: retry.then(|| "Try again".to_string()), owner: "drive".into(), until },
                    s.clone(),
                ));
                self.big = None;
                self.refresh(ctx);
                return;
            }
            if job.phase == "done" && s.kind == BigKind::Move && !s.was.is_empty() {
                let step = if s.is_dir {
                    undo::Step::Folder { id: String::new(), was: s.was.clone(), now: s.now.clone() }
                } else {
                    undo::Step::File { id: s.file_id.clone(), was: s.was.clone(), now: s.now.clone() }
                };
                self.undo.record(format!("{} moved to {}", s.name, s.to), vec![step]);
            }
            self.refresh(ctx);
            self.reload_access(ctx);
        }
        let Some(job) = self.big.as_mut() else { return };
        let bar = job.bar();
        let width = starbase_design::ui::job_bar_width(page.width());
        let at = egui::pos2(
            page.left() + starbase_design::ui::job_bar::JOB_BAR_INSET,
            ctx.content_rect().bottom() - starbase_design::ui::message_bar::MESSAGE_BAR_MARGIN,
        );
        let out = starbase_design::ui::job_bar(ctx, at, width, &bar);
        if let Some(r) = out.bar {
            house::target(ctx, "bigmove-bar", r);
            if ctx.pointer_hover_pos().is_some_and(|p| r.contains(p)) && job.settled {
                job.until = job.until.max(now + 1.0);
            }
        }
        if let Some(r) = out.action {
            house::target(ctx, if bar.state == JobState::Running { "bigmove-bar:cancel" } else { "bigmove-bar:undo" }, r);
        }
        if out.action_clicked {
            if bar.state == JobState::Running {
                job.cancelling = true;
                let url = format!("api/transfers/{}/cancel", job.id);
                self.big_call(ctx, Method::Post, url, BigAsk::Cancel);
            } else {
                self.big = None;
                self.undo(ctx);
            }
            return;
        }
        if job.settled && now >= job.until {
            self.big = None;
        } else if job.settled {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    /// The failure note (house message bar): "Try again" sends the same move again.
    fn big_message_ui(&mut self, ctx: &egui::Context) {
        let Some((m, start)) = self.big_message.take() else { return };
        let mut msg = Some(m);
        let out = starbase_design::ui::message_bar(ctx, crate::theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            let start = BigStart { kind: BigKind::Move, ..start };
            let url = start.url.clone();
            call_any(&self.store, &self.inbox, ctx, Method::Post, url, None, move |r| match r {
                Ok(b) => Reply::Moving(start, serde_json::from_slice(&b).unwrap_or_default()),
                Err(e) => Reply::Big(BigAsk::Cancel, Err(e.1)),
            });
        } else if !out.closed && msg.is_some() {
            self.big_message = msg.map(|m| (m, start));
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
}

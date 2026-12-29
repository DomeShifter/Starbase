//! Many files as one job (card 189 slice 5): Move to bin on more than [`BATCH_FROM`] files sends ONE
//! request (`POST api/files/batch`); the server works through them in the background and this
//! file follows it (`GET api/files/batch/<job>` about once a second) on the shared job bar
//! (`starbase_design::ui::job_bar`, bottom-left of the page). The list is read again ONCE, at the
//! end (the count in the top row stays as it was until then). One Ctrl+Z / Undo puts back
//! everything that went (one `Step::Batch`, sent as one restore job), also when it is pressed while
//! the job still runs: it then waits for the end (undo.rs, card 539). Cancel half-way keeps what is
//! done (with Undo). Refused items are listed with the reason. After a page reload a running job's
//! bar comes back from `GET api/files/batch`.

use super::*;
use starbase_design::ui::job_bar::thousands;
use starbase_design::ui::{JobKind, JobState};

/// More files than this go as one batch job.
pub(super) const BATCH_FROM: usize = 20;
/// How often a running job is asked how far it got.
const POLL_EVERY: f64 = 1.0;
/// A start that got no answer: how often the server is asked whether it ran, and how many times at most (two minutes).
const ASK_LOST_EVERY: f64 = 4.0;
const ASK_LOST_MOST: u32 = 30;

/// What a batch request's answer is for.
pub(super) enum BatchAsk {
    Started,
    /// The start request's answer was lost: the server may have begun it all the same.
    Lost,
    Status,
    /// The server no longer knows the job this asked about.
    Gone(String),
    /// The caller's jobs, after a page load.
    Mine,
    Cancel,
}

/// What Ctrl+Z adds after a delete of which nothing is in the person's own Bin.
pub(super) const ONLY_THEY: &str = "What isn't in your Bin is in someone else's, and only they can put it back.";

const LOST: &str = "The connection was lost, so it isn't known what went to the Bin. Look at the pictures here.";

/// One file in a Bin, as an Undo sends it back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Back {
    /// Its name in the Bin, and where it was.
    pub bin: String,
    pub original: String,
    /// Whose Bin ("" = my own), and there its file id: what the server tells it by.
    pub space: String,
    pub id: String,
    /// The RAW file of a picture: the [`Back::key`] of that picture, with which it counts as one ("" = its own).
    pub part_of: String,
    /// The job that put it there ("" = not known): what is in the Bin by a later delete isn't for this Undo.
    pub job: String,
}

impl Back {
    #[cfg(test)]
    pub fn mine(bin: &str, original: &str) -> Back {
        Back { bin: bin.into(), original: original.into(), ..Default::default() }
    }
    /// Two Bins can hold the same name.
    fn key(&self) -> String {
        bin_key(&self.space, &self.bin)
    }
}

fn bin_key(space: &str, bin: &str) -> String {
    if space.is_empty() { bin.to_string() } else { format!("{space}/{bin}") }
}

/// The job the bar follows.
#[derive(Clone, Debug, Default)]
pub(super) struct Job {
    /// The server's job id ("" until the start request is answered).
    pub id: String,
    /// "bin", "move" or "restore".
    pub op: String,
    /// A move's target folder, as the bar names it; whose Bin others' pictures go to ("Ann's Bin").
    pub place: String,
    /// What an Undo of a move sends back: the server's `undo` item per moved file.
    pub back_move: Vec<Json>,
    pub total: usize,
    pub done: usize,
    pub moved: usize,
    /// "running", "done", "cancelled", "failed".
    pub state: String,
    /// The server's sentence about why it broke off.
    pub message: String,
    /// It broke off and the server couldn't save how far it was: `moved` may be too low.
    pub unsure: bool,
    /// (name, why) of refused items.
    pub refused: Vec<(String, String)>,
    /// What an Undo sends back.
    pub back: Vec<Back>,
    /// Chosen too, but left out before it began.
    pub left_out: usize,
    /// An undo: how many were back before it, and (was, is) of what has another name now.
    pub already: usize,
    pub renamed: Vec<(String, String)>,
    pub photos: bool,
    pub reloaded: bool,
    /// File id → name, for listing refused items.
    pub names: HashMap<String, String>,
    /// Sent with the start of a Bin job of others' pictures, and named by the server's record of it: a job whose
    /// start got no answer is known by it.
    pub mark: String,
    /// RAW files that go with their picture: file id (an undo: key in the Bin) → the picture's. Both count as one.
    pub with: HashMap<String, String>,
    /// How many files went, each RAW file counted too.
    pub files: usize,
    /// What failed only for the moment, so that it can be asked for again (keys as in `handled`).
    pub again: std::collections::HashSet<String>,
    pub polling: bool,
    pub next_poll: f64,
    /// When the finished bar goes.
    pub until: f64,
    /// Ended: the undo step is recorded and the list read again.
    pub settled: bool,
    pub cancelling: bool,
    /// The action it is, for Undo (None: begun in another tab or before the page was reloaded, so
    /// Ctrl+Z here leaves it alone; its bar still offers Undo).
    pub group: Option<u64>,
    /// It IS an undo: the action it undoes.
    pub undo_of: Option<undo::Action>,
    /// An undo: how many items it can't put back, as they went to someone else's Bin.
    pub elsewhere: usize,
    /// The items it is done with (an undo: their names in the Bin, or ids).
    pub handled: std::collections::HashSet<String>,
}

/// Home's state for the many-file job (card 348 H3b).
#[derive(Default)]
pub(super) struct Batches {
    /// The job on the job bar.
    pub(super) job: Option<Job>,
    /// Asked the server for a job left running (page reload) once.
    pub(super) checked: bool,
    /// Its start was sent and the answer lost ([`Home::lost_found`]).
    lost: Option<Lost>,
}

/// A start that got no answer. The server is asked until it says whether the job ran.
struct Lost {
    job: Job,
    /// When it is asked next (None: it is being asked), and how often it couldn't say.
    ask: Option<f64>,
    failed: u32,
}

impl Job {
    fn kind(&self) -> JobKind {
        match self.op.as_str() {
            "restore" => JobKind::Restore,
            "move" => JobKind::Move(self.place.clone()),
            "bin" if !self.place.is_empty() => JobKind::Move(self.place.clone()),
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
        if bar.action.as_deref() == Some("Undo") && (self.undo_of.is_some() || (self.back.is_empty() && self.back_move.is_empty())) {
            bar.action = None;
        }
        // An undo that ended, with something that can be asked for once more.
        let broke_off = self.state == "failed" && (self.undo_of.is_some() || self.op == "restore");
        if (self.state == "done" || broke_off) && self.rest().is_some() {
            bar.action = Some("Try again".into());
        }
        if bar.state == JobState::Running {
            return bar;
        }
        let mut more = Vec::new();
        if broke_off {
            bar.warn = true;
            if self.unsure {
                bar.title = "The Undo broke off".into();
                let places = if self.op == "move" { self.look() } else { "in the folder and the Bin" };
                more.push(format!("Look {places} to see what is back."));
            } else if self.moved == 0 {
                bar.title = if self.op == "move" { "Nothing was moved back" } else { "Nothing was put back" }.into();
            }
            if !self.unsure && !self.message.is_empty() {
                more.push(self.message.clone());
            }
        }
        if self.already > 0 {
            if self.already == self.moved && self.refused.is_empty() && self.state == "done" {
                bar.title = if self.moved == 1 { "It was back already".into() } else { format!("All {} were back already", thousands(self.moved)) };
            } else {
                more.push(if self.already == 1 { "1 was back already.".into() } else { format!("{} were back already.", thousands(self.already)) });
            }
        }
        match self.renamed.as_slice() {
            [] => {}
            [(was, is)] => more.push(format!("\u{201c}{was}\u{201d} is now called \u{201c}{is}\u{201d}.")),
            many => more.push(format!("{} have another name now.", thousands(many.len()))),
        }
        match self.left_out {
            0 => {}
            1 => more.push("1 was left out.".into()),
            n => more.push(format!("{} were left out.", thousands(n))),
        }
        // An undo says what it can't bring back.
        match self.elsewhere {
            0 => {}
            1 => more.push("1 is in someone else's Bin: only they can put it back.".into()),
            n => more.push(format!("{n} are in someone else's Bin: only they can put them back.")),
        }
        if !more.is_empty() {
            let more = more.join(" ");
            bar.detail = Some(bar.detail.map_or(more.clone(), |d| format!("{}. {more}", d.trim_end_matches('.'))));
        }
        bar
    }

    /// Where to look when how it ended isn't known.
    fn look(&self) -> &'static str {
        match self.op.as_str() {
            "move" => "in both folders",
            "bin" if !self.place.is_empty() => "at the pictures",
            _ => "in the Bin",
        }
    }

    /// What of an undo can be asked for again: all it hasn't put back when it was cancelled or broke off, and
    /// what failed only for the moment when it went to its end.
    fn rest(&self) -> Option<undo::Action> {
        let mut a = self.undo_of.clone()?;
        let open = |key: &str| if self.state == "done" { self.again.contains(key) } else { !self.handled.contains(key) };
        let left = match a.steps.as_mut_slice() {
            [undo::Step::Batch { items, .. }] => {
                items.retain(|i| open(&i.key()));
                items.len()
            }
            [undo::Step::BatchMove { items }] => {
                items.retain(|i| i["id"].as_str().map_or(self.state != "done", open));
                items.len()
            }
            _ => 0,
        };
        (left > 0).then_some(a)
    }

    /// What undoes this job (None: nothing it did can be undone from here).
    fn step(&self) -> Option<undo::Step> {
        if !self.back.is_empty() {
            return Some(undo::Step::Batch { items: self.back.clone(), elsewhere: self.files.saturating_sub(self.back.len()) });
        }
        (!self.back_move.is_empty()).then(|| undo::Step::BatchMove { items: self.back_move.clone() })
    }

    /// Whether the server's job `r` is the one this start began.
    fn is_this(&self, r: &Json) -> bool {
        !self.mark.is_empty() && r["mark"] == self.mark.as_str()
    }

    /// How many pictures these files are: one and its RAW file are one.
    fn pictures<'a>(&'a self, files: impl Iterator<Item = &'a String>) -> usize {
        files.map(|f| self.with.get(f).unwrap_or(f)).collect::<std::collections::HashSet<_>>().len()
    }

    /// Takes in a status answer (`GET api/files/batch/<job>`); `mine` is the caller's own space
    /// (only items from it can be put back by Undo).
    pub(super) fn update(&mut self, v: &Json, mine: &str) {
        self.id = v["job"].as_str().unwrap_or(&self.id).to_string();
        self.op = v["op"].as_str().unwrap_or(&self.op).to_string();
        self.state = v["state"].as_str().unwrap_or("running").to_string();
        self.message = v["message"].as_str().unwrap_or("").to_string();
        self.unsure = v["unsure"] == true;
        self.total = v["total"].as_u64().map_or(self.total, |n| n as usize);
        self.done = v["done"].as_u64().unwrap_or(0) as usize;
        let results = v["results"].as_array().cloned().unwrap_or_default();
        // The server's count: a job read long after its end has only counts, no items (card 271).
        self.moved = v["moved"].as_u64().map_or(results.len(), |n| n as usize);
        self.files = self.moved;
        self.back = results
            .iter()
            .filter(|_| self.op == "bin")
            .filter_map(|r| {
                let s = |k: &str| r[k].as_str().map(str::to_string);
                let space = s("space").filter(|w| w != mine).unwrap_or_default();
                let id = if space.is_empty() { String::new() } else { s("id")? };
                let raw = r["id"].as_str().and_then(|i| self.with.get(i));
                let of = raw.and_then(|main| results.iter().find(|m| m["id"] == main.as_str()));
                let part_of = of.and_then(|m| Some(bin_key(&space, m["bin"].as_str()?))).unwrap_or_default();
                Some(Back { bin: s("bin")?, original: s("original")?, space, id, part_of, job: self.id.clone() })
            })
            .collect();
        self.back_move =
            if self.op == "move" { results.iter().filter(|r| r["undo"].is_object()).map(|r| r["undo"].clone()).collect() } else { Vec::new() };
        let restore = self.op == "restore";
        let key = |r: &Json| match r["bin"].as_str().filter(|_| restore) {
            Some(bin) => Some(bin_key(r["space"].as_str().filter(|w| *w != mine).unwrap_or(""), bin)),
            None => r["id"].as_str().map(str::to_string),
        };
        self.handled = results.iter().filter_map(key).collect();
        let already: Vec<String> = results.iter().filter(|r| restore && r["already"] == true).filter_map(key).collect();
        self.already = self.pictures(already.iter());
        self.renamed = results
            .iter()
            .filter(|_| restore)
            .filter_map(|r| {
                let (was, is) = (self.names.get(&key(r)?)?, name_of(r["path"].as_str().filter(|p| !p.is_empty())?));
                (was != is).then(|| (was.clone(), is.to_string()))
            })
            .collect();
        let failed = v["failed"].as_array().map_or(&[][..], Vec::as_slice);
        // Read long after its end, an undo names what failed but no longer what failed only for the moment:
        // all of it may be asked for again, and the server judges anew.
        let unmarked = restore && v["summary"] == true;
        self.again = failed.iter().filter(|f| unmarked || f["again"] == true).filter_map(key).collect();
        let both = |f: &&Json| {
            // Its picture failed too: one line for the two.
            let of = key(f).and_then(|k| self.with.get(&k));
            of.is_none_or(|main| !failed.iter().any(|m| key(m).as_ref() == Some(main)))
        };
        self.refused = failed
            .iter()
            .filter(both)
            .filter_map(|f| {
                let id = key(f)?;
                let name = self.names.get(&id).cloned().unwrap_or_else(|| name_of(&id).to_string());
                Some((name, f["why"].as_str().unwrap_or("").to_string()))
            })
            .collect();
        // Counted in pictures, as the question did, as long as the server names the files.
        if !self.with.is_empty() && results.len() == self.files {
            let no: Vec<String> = failed.iter().filter_map(key).collect();
            self.total = self.total.saturating_sub(self.with.len());
            self.moved = self.pictures(self.handled.iter());
            self.done = self.pictures(self.handled.iter().chain(&no));
        }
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

/// The body that puts `items` back as one job.
pub(super) fn restore_body(items: &[Back]) -> Vec<u8> {
    let item = |i: &Back| {
        let mut v = serde_json::json!({"bin": i.bin, "original": i.original});
        if !i.space.is_empty() {
            (v["space"], v["id"]) = (i.space.as_str().into(), i.id.as_str().into());
        }
        if !i.job.is_empty() {
            v["job"] = i.job.as_str().into();
        }
        v
    };
    serde_json::json!({"op": "restore", "items": items.iter().map(item).collect::<Vec<_>>()}).to_string().into_bytes()
}

impl Home {
    fn my_space(&self) -> String {
        if self.accounts { self.space.clone() } else { String::new() }
    }

    fn batch_call(&self, ctx: &egui::Context, method: Method, url: String, body: Option<Vec<u8>>, ask: BatchAsk) {
        call_any(&self.store, &self.inbox, ctx, method, url, body, move |r| {
            // No connection, or no word from the server itself: that isn't a refusal.
            let lost = matches!(&r, Err((s, _)) if undo::lost(*s));
            let ask = if lost && matches!(ask, BatchAsk::Started) { BatchAsk::Lost } else { ask };
            Reply::Batch(ask, r.map(|b| serde_json::from_slice(&b).unwrap_or_default()).map_err(|e| e.1))
        });
    }

    /// Asks how far job `id` got.
    fn batch_poll(&self, ctx: &egui::Context, id: String) {
        call_any(&self.store, &self.inbox, ctx, Method::Get, format!("api/files/batch/{id}"), None, move |r| match r {
            Err((404, e)) => Reply::Batch(BatchAsk::Gone(id), Err(e)),
            r => Reply::Batch(BatchAsk::Status, r.map(|b| serde_json::from_slice(&b).unwrap_or_default()).map_err(|e| e.1)),
        });
    }

    /// A job on the bar still runs.
    pub(super) fn job_running(&self) -> bool {
        self.batch.job.as_ref().is_some_and(|j| !j.settled)
    }

    /// The bar shows a job that was not begun on this page, with something to undo.
    pub(super) fn job_of_another_tab(&self) -> bool {
        self.batch.job.as_ref().is_some_and(|j| j.group.is_none() && j.undo_of.is_none())
    }

    /// Move to bin on many files: one job.
    pub(super) fn bin_as_job(&mut self, ctx: &egui::Context, ids: Vec<String>, left_out: usize) {
        let names = ids.iter().filter_map(|id| Some((id.clone(), self.file(id)?.name.clone()))).collect();
        let group = Some(self.undo.start(String::new(), 1, false));
        self.batch.job = Some(Job {
            op: "bin".into(),
            total: ids.len(),
            state: "running".into(),
            photos: self.photos.on,
            names,
            left_out,
            group,
            ..Default::default()
        });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(bin_body(&ids)), BatchAsk::Started);
        self.selected.clear();
    }

    /// Others' pictures to the Bins that were said in the question (photo_bin.rs): always one job, whose bar has the Undo.
    pub(super) fn bin_theirs_as_job(&mut self, ctx: &egui::Context, go: photo_bin::Go) {
        let group = Some(self.undo.start(String::new(), 1, false));
        let mark = format!("{:013x}", kanban_model::random_52_bits());
        let body = serde_json::json!({"op": "bin", "ids": go.ids, "bins": go.spaces, "mark": mark}).to_string().into_bytes();
        self.batch.job = Some(Job {
            op: "bin".into(),
            place: go.place,
            total: go.pictures,
            mark,
            with: go.with,
            state: "running".into(),
            photos: true,
            names: go.names,
            left_out: go.left_out,
            group,
            ..Default::default()
        });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(body), BatchAsk::Started);
        self.selected.clear();
    }

    /// Move on many files: one job.
    pub(super) fn move_as_job(&mut self, ctx: &egui::Context, ids: Vec<String>, folder: &str) {
        let names = ids.iter().filter_map(|id| Some((id.clone(), self.file(id)?.name.clone()))).collect();
        let place = self.folder_label(folder);
        let group = Some(self.undo.start(String::new(), 1, false));
        self.batch.job = Some(Job {
            op: "move".into(),
            place,
            total: ids.len(),
            state: "running".into(),
            photos: self.photos.on,
            names,
            group,
            ..Default::default()
        });
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(move_body(&ids, folder)), BatchAsk::Started);
        self.selected.clear();
    }

    /// Undo of a big Bin or a big Move: one job the other way, followed on the same bar.
    pub(super) fn undo_as_job(&mut self, ctx: &egui::Context, action: undo::Action) {
        let mut job = Job { state: "running".into(), photos: self.photos.on, ..Default::default() };
        let body = match action.steps.as_slice() {
            [undo::Step::Batch { items, elsewhere }] => {
                job.elsewhere = *elsewhere;
                job.op = "restore".into();
                let keys: std::collections::HashSet<String> = items.iter().map(Back::key).collect();
                job.with = items.iter().filter(|i| keys.contains(&i.part_of)).map(|i| (i.key(), i.part_of.clone())).collect();
                job.total = items.len() - job.with.len();
                job.names = items.iter().map(|i| (i.key(), name_of(&i.original).to_string())).collect();
                restore_body(items)
            }
            [undo::Step::BatchMove { items }] => {
                job.op = "move".into();
                job.total = items.len();
                job.place = items.first().and_then(|i| i["folder"].as_str()).map(|f| self.folder_label(f)).unwrap_or_default();
                unmove_body(items)
            }
            _ => return,
        };
        self.undo.undoing = Some((1, Vec::new(), action.label.clone()));
        job.undo_of = Some(action);
        self.batch.job = Some(job);
        self.batch_call(ctx, Method::Post, "api/files/batch".into(), Some(body), BatchAsk::Started);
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
            (ask @ (BatchAsk::Started | BatchAsk::Lost), Err(e)) => {
                let lost = matches!(ask, BatchAsk::Lost);
                let theirs = |j: &mut Job| j.op == "bin" && !j.place.is_empty();
                let kept = if lost { self.batch.job.take_if(theirs) } else { None };
                let says = if kept.is_some() { LOST.into() } else { e };
                if let Some(job) = kept {
                    // Others' pictures may be gone from here now, and the Undo is what brings them back: the server
                    // is asked which jobs it has (below), and this one is known by its mark.
                    self.lost_not_found(now); // an earlier one
                    self.batch.lost = Some(Lost { job, ask: None, failed: 0 });
                }
                if let Some(j) = self.batch.job.take() {
                    if let Some(g) = j.group {
                        if lost {
                            self.undo.cannot(g, format!("The connection was lost: look {} to see what went.", j.look()));
                        }
                        self.undo.answered(g, None, now);
                    }
                    if let Some(action) = j.undo_of {
                        self.undo.undoing = None;
                        self.undo.put_back(action);
                    }
                }
                self.error = Some(says);
                if lost {
                    // If it does run, it gets its bar back, with that bar's own Undo.
                    self.batch.checked = false;
                    self.refresh(ctx);
                }
                // Nothing was binned: a person's page shows its pictures again, and so do others' folders.
                if !self.photos.person_files_changed(ctx, &self.store, false) && self.photos.on && self.photos.bin_asks {
                    self.photos.list_here(ctx, &self.store);
                }
            }
            (BatchAsk::Status, Ok(v)) => {
                if let Some(j) = self.batch.job.as_mut().filter(|j| v["job"].as_str() == Some(j.id.as_str())) {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY;
                    j.update(&v, &mine);
                }
            }
            (BatchAsk::Gone(id), _) => {
                // How it ended can't be known any more: say so, and let go of it (a waiting Undo too).
                if let Some(j) = self.batch.job.take_if(|j| j.id == id) {
                    if let Some(g) = j.group {
                        self.undo.cannot(g, format!("Look {} to see what went.", j.look()));
                        self.undo.answered(g, None, now);
                    }
                    if j.undo_of.is_some() {
                        self.undo.undoing = None;
                    }
                    let look = j.look();
                    self.error =
                        Some(format!("The server no longer knows how this ended, so it can't be undone here. Look {look} to see what went."));
                    self.refresh(ctx);
                }
            }
            (BatchAsk::Status, Err(_)) => {
                if let Some(j) = self.batch.job.as_mut() {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY * 3.0;
                }
            }
            (BatchAsk::Mine, Err(_)) => {
                self.copies_not_found(now);
                self.lost_not_told(now);
            }
            (BatchAsk::Mine, Ok(v)) => {
                self.copies_found(ctx, &v);
                self.lost_found(&v, &mine, now);
                if self.batch.job.is_none()
                    && let Some(r) = v.as_array().into_iter().flatten().find(|r| r["state"] == "running" && r["op"] != "copy")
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

    /// A start whose answer was lost: did it run after all? Its bar comes back with its Undo, ended or not.
    fn lost_found(&mut self, jobs: &Json, mine: &str, now: f64) {
        let Some(jobs) = jobs.as_array() else { return self.lost_not_told(now) };
        let Some(lost) = self.batch.lost.as_mut() else { return };
        let Some(r) = jobs.iter().find(|r| lost.job.is_this(r)) else { return self.lost_not_found(now) };
        if self.batch.job.is_some() {
            // It ran: it gets the bar when the job on it is over.
            lost.ask = Some(now + ASK_LOST_EVERY);
            return;
        }
        let Some(Lost { job: mut j, .. }) = self.batch.lost.take() else { return };
        j.next_poll = now + POLL_EVERY;
        j.update(r, mine);
        self.batch.job = Some(j);
        self.error.take_if(|e| e == LOST);
    }

    /// The server couldn't say which jobs it has: it is asked again, but not for ever.
    fn lost_not_told(&mut self, now: f64) {
        let Some(lost) = self.batch.lost.as_mut() else { return };
        lost.failed += 1;
        lost.ask = Some(now + ASK_LOST_EVERY);
        if lost.failed >= ASK_LOST_MOST {
            self.lost_not_found(now);
        }
    }

    /// Asks again whether a lost start ran, once it is time: not while another job has the bar, nor while the page
    /// says that it has no connection.
    fn ask_for_lost(&mut self, ctx: &egui::Context, now: f64) {
        let Some(at) = self.batch.lost.as_ref().and_then(|l| l.ask) else { return };
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((at - now).max(0.5)));
        if now >= at && self.batch.job.is_none() && !self.store.reconnecting() {
            self.batch.lost.iter_mut().for_each(|l| l.ask = None);
            self.batch_call(ctx, Method::Get, "api/files/batch".into(), None, BatchAsk::Mine);
        }
    }

    fn lost_not_found(&mut self, now: f64) {
        let Some(Lost { job: j, .. }) = self.batch.lost.take() else { return };
        if let Some(g) = j.group {
            self.undo.cannot(g, format!("The connection was lost: look {} to see what went.", j.look()));
            self.undo.answered(g, None, now);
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
        self.ask_for_lost(ctx, now);
        let Some(job) = self.batch.job.as_mut() else { return };
        let running = job.job_state() == JobState::Running;
        if running && !job.id.is_empty() && !job.polling && now >= job.next_poll {
            job.polling = true;
            let id = job.id.clone();
            self.batch_poll(ctx, id);
        }
        let Some(job) = self.batch.job.as_mut() else { return };
        if !running && !job.settled {
            job.settled = true;
            // As long as the shared Undo toast (Message: 8 s with an action, kept while hovered).
            job.until = starbase_design::ui::Message::new(now, "job-bar", "", Some("Undo")).until;
            if job.undo_of.is_some() {
                self.undo.undoing = None;
                if let Some(rest) = job.rest() {
                    self.undo.put_back(rest);
                }
            } else if let Some(g) = job.group {
                let step = job.step();
                if step.is_none() && job.moved > 0 {
                    let why = if job.op == "move" { format!("Look in {}.", job.place) } else { ONLY_THEY.to_string() };
                    self.undo.cannot(g, why);
                }
                self.undo.job_ended(g, job.bar().title, step, now);
            }
            self.refresh(ctx);
            self.reload_access(ctx);
            if self.photos.on && self.photos.folder.is_some() {
                self.photos.relist_until = now + photos::PASTE_RELIST_FOR;
                // The job is done on the server: the months are asked again in full (see `Months::gone`).
                self.photos.months.fresh = true;
                if !self.photos.person_files_changed(ctx, &self.store, true) {
                    self.photos.list_here(ctx, &self.store);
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
            } else if let Some(job) = self.batch.job.take() {
                // This bar's own job, whatever was done since (an undo: what is left of it, `rest`). One of
                // another tab becomes an action of this one only now, by the click.
                let which = job
                    .undo_of
                    .as_ref()
                    .map(|a| a.serial)
                    .or(job.group)
                    .or_else(|| self.undo.record(bar.title.clone(), job.step().into_iter().collect()));
                if which.is_some() {
                    self.undo_one(ctx, which);
                }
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
        // Someone else's file went to their own Bin: the Undo says whose, and which file (card 586).
        let anns = Back {
            bin: "b.jpg".into(),
            original: "ann/b.jpg".into(),
            space: "ann".into(),
            id: "f2".into(),
            job: "ab12".into(),
            ..Default::default()
        };
        let own = |bin, was| Back { job: "ab12".into(), ..Back::mine(bin, was) };
        assert_eq!(j.back, vec![own("a.jpg", "me/A/a.jpg"), anns, own("c.jpg", "me/A/c.jpg")]);
        let sent: Json = serde_json::from_slice(&restore_body(&j.back)).unwrap();
        assert_eq!(sent["items"][1], serde_json::json!({"bin": "b.jpg", "original": "ann/b.jpg", "space": "ann", "id": "f2", "job": "ab12"}));
        assert_eq!(sent["items"][0], serde_json::json!({"bin": "a.jpg", "original": "me/A/a.jpg", "job": "ab12"}));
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
        assert_eq!(restore_body(&[Back::mine("a.jpg", "me/a.jpg")]), br#"{"items":[{"bin":"a.jpg","original":"me/a.jpg"}],"op":"restore"}"#.to_vec());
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

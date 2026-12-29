//! "Copy to my files" (card 586): pictures others shared with me become copies I own, in a folder of
//! mine. Photos asks where ([`Home::copy_window_ui`], the house's Move to… window), the server copies
//! in the background (`POST api/files/batch`, op "copy") and this file follows each job on a bar of its
//! own, above the bars of a big Move or Bin. Pictures that are in that folder already are never copied
//! by themselves: the bar asks, and stays until it is answered or closed. After a page reload the bars
//! come back from `GET api/files/batch` (running ones, and ended ones nobody has seen the end of).

use super::*;
use starbase_design::ui::{CopyAnswer, CopyEnd, CopyRun, CopyStop, JobBar, copy_words};

/// The folder the last copies went to; the window opens in it.
const LAST_FOLDER: &str = "starsheets_home_photos_copy_folder";
/// How often a running copy is asked how far it got.
const POLL_EVERY: f64 = 1.0;
/// How long after a lost answer the server is asked again.
const ASK_AGAIN: f64 = 5.0;
/// When, after a copy ended, Photos' numbers are read again (the server reads the new pictures in the background).
const RECOUNT: [f64; 3] = [0.0, 4.0, 12.0];
/// What Ctrl+Z says after a copy (there may be work on the copies already).
pub(super) const NO_UNDO: &str = "Delete the copies instead.";

/// What is asked to be copied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::home) struct Wanted {
    /// The files (a picture with a RAW file beside it is both).
    pub ids: Vec<String>,
    /// How many pictures that is.
    pub pictures: usize,
    /// Ticked, but from a shared album: only to look at, so not among `ids`.
    pub left_out: usize,
    /// File id → name.
    pub names: HashMap<String, String>,
}

/// The window that asks where.
struct Chooser {
    want: Wanted,
    flow: starbase_design::ui::move_file::MoveFlow,
    /// Opened from the open picture, which covers the page and its bars.
    from_viewer: bool,
}

/// What a request's answer is for.
pub(super) enum CopyAsk {
    /// The start of the copy with this key.
    Started(u64, Begun),
    /// How far a job got, or (ended) where its folder is now.
    Status(String),
    /// Where a job's folder is now, to open it; what this page knew of it: the folder, and whether Photos shows it.
    Open(String, String, bool),
    Cancel(String),
    /// × on the bar of a copy that would go on later: cancelled, so that it doesn't.
    Closed(String),
    /// "Skip", or closed, about a job's pictures that were there already.
    Skip(String),
    /// "Copy anyway" about them, and its number in Undo.
    Again(String, u64),
}

/// What waits for the server's word that a copy began.
pub(super) struct Begun {
    /// Its number in Undo.
    group: u64,
    /// The ticks it was made from (None: from the open picture).
    ticked: Option<HashSet<String>>,
}

/// One copy, from the click to the end of its bar.
#[derive(Clone, Debug, Default)]
struct CopyJob {
    key: u64,
    /// The server's job id ("" until the start is answered).
    id: String,
    folder: String,
    /// `folder` as the bar names it.
    place: String,
    total: usize,
    done: usize,
    copied: usize,
    /// Those still to be answered for: (name, the name of the one that is there).
    there: Vec<(String, String)>,
    locked: usize,
    left_out: usize,
    /// Its start's answer was lost: some ticked ones may have been only to look at.
    maybe_left_out: bool,
    skipped: usize,
    refused: Vec<(String, String)>,
    in_photos: bool,
    /// "running", "done", "cancelled", "failed".
    state: String,
    waiting: bool,
    stop: Option<CopyStop>,
    names: HashMap<String, String>,
    /// The copy whose "Copy anyway" this one is: at the end both are told as one.
    before: Option<Box<CopyEnd>>,
    from_viewer: bool,
    reloaded: bool,
    cancelling: bool,
    /// The answer about the ones already there, or the × of its bar, is on its way.
    answering: bool,
    /// Its bar was closed: not drawn, but kept until the server has said what came of it.
    hidden: bool,
    /// The server knows that this end was read.
    seen: bool,
    /// Ended: ask where its folder is now.
    look: bool,
    polling: bool,
    next_poll: f64,
    settled: bool,
    /// When the ended bar goes away (None: it hasn't been drawn yet).
    until: Option<f64>,
}

impl CopyJob {
    fn running(&self) -> bool {
        self.state == "running"
    }

    /// Takes in a status answer. `name`: a file's name, if it is known here.
    fn update(&mut self, v: &Json, name: impl Fn(&str) -> Option<String>) {
        let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
        self.total = n("total");
        self.done = n("done");
        self.copied = n("copied");
        self.locked = n("locked_left");
        self.waiting = v["waiting"] == true;
        self.in_photos = v["in_photos"] == true;
        self.state = v["state"].as_str().unwrap_or("failed").to_string();
        let words = |r: &Json, k: &str| r[k].as_str().unwrap_or("").to_string();
        self.there = still_asked(v).iter().map(|r| (words(r, "name"), words(r, "there_name"))).collect();
        self.refused = v["failed"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let id = words(r, "id");
                (self.names.get(&id).cloned().or_else(|| name(&id)).unwrap_or_default(), words(r, "why"))
            })
            .collect();
        self.stop = (self.state == "failed").then(|| stop_of(v));
    }

    /// Takes in a status or list entry of this job, whose state may be another one now. `to`: its folder and name.
    /// `names`: of the files it names, those known here.
    fn take(&mut self, v: &Json, to: Option<(String, String)>, names: &HashMap<String, String>) {
        self.update(v, |id| names.get(id).cloned());
        self.moved_to(to);
        self.until = None;
        self.settled &= !self.running();
    }

    fn run(&self) -> CopyRun {
        CopyRun {
            place: self.place.clone(),
            total: self.total,
            done: self.done,
            waiting: self.waiting,
            cancelling: self.cancelling,
            reloaded: self.reloaded,
        }
    }

    /// The folder, as the server says it is now, and its name.
    fn moved_to(&mut self, to: Option<(String, String)>) {
        if let Some((folder, place)) = to {
            (self.folder, self.place) = (folder, place);
        }
    }

    /// How it ended, together with the copy it goes on from.
    fn end(&self) -> CopyEnd {
        let mut e = CopyEnd {
            place: self.place.clone(),
            cancelled: self.state == "cancelled",
            stop: self.stop.clone(),
            total: self.total,
            copied: self.copied,
            there: self.there.len(),
            skipped: self.skipped,
            refused: self.refused.clone(),
            left_out: self.left_out,
            maybe_left_out: self.maybe_left_out,
            locked: self.locked,
            in_photos: self.in_photos,
        };
        if let Some(b) = &self.before {
            e.total = b.total;
            e.copied += b.copied;
            e.left_out += b.left_out;
            e.maybe_left_out |= b.maybe_left_out;
            e.locked += b.locked;
            e.refused.splice(0..0, b.refused.iter().cloned());
        }
        e
    }

    /// Its pictures that are there already are still to be answered for.
    fn asks(&self) -> bool {
        !self.running() && self.state == "done" && !self.there.is_empty()
    }

    /// The server's list or status `v` says that the question was answered, not here or without this page hearing it.
    fn answered_elsewhere(&self, v: &Json) -> bool {
        self.asks() && !self.answering && v["state"] == "done" && still_asked(v).is_empty()
    }
}

/// The pictures a status or list entry still asks about: its rows. (`there_n` says how many there were, also after
/// the answer.)
fn still_asked(v: &Json) -> &[Json] {
    v["there"].as_array().map_or(&[], Vec::as_slice)
}

/// Why the server stopped, from its status.
fn stop_of(v: &Json) -> CopyStop {
    let message = v["message"].as_str().unwrap_or("");
    if v["can_cancel"] == true {
        return CopyStop::Stalled;
    }
    if let (Some(needed), Some(free)) = (v["needed"].as_u64(), v["free"].as_u64()) {
        return CopyStop::NoRoom(needed, free);
    }
    match message {
        m if m.starts_with("The disk is full") => CopyStop::DiskFull,
        m if m.starts_with("The folder for the copies is gone") => CopyStop::FolderGone,
        m if m.starts_with("Starbase couldn't read who shares what") => CopyStop::Unsure,
        "" => CopyStop::Other("Copying stopped.".into()),
        m => CopyStop::Other(m.to_string()),
    }
}

/// Every copy this page knows of.
#[derive(Default)]
pub(super) struct Copies {
    jobs: Vec<CopyJob>,
    chooser: Option<Chooser>,
    /// The job whose question is open.
    asking: Option<String>,
    next: u64,
    /// A start's answer was lost: when to ask the server which copies it has.
    recheck: Option<f64>,
    /// That start left out pictures that are only to look at.
    lost_left_out: bool,
    /// When Photos' numbers are to be read again.
    recount: Vec<f64>,
}

impl Copies {
    /// One of its windows is open: the keys are for that one.
    pub(super) fn window_open(&self) -> bool {
        self.chooser.is_some() || self.asking.is_some()
    }

    fn by_id(&mut self, id: &str) -> Option<&mut CopyJob> {
        self.jobs.iter_mut().find(|j| !id.is_empty() && j.id == id)
    }

    fn drop_id(&mut self, id: &str) {
        self.jobs.retain(|j| j.id != id);
        self.asking.take_if(|a| a == id);
    }

    /// The new folder `path` made in the window, if that is open.
    pub(super) fn made_folder(&mut self, path: &str) {
        if let Some(c) = self.chooser.as_mut() {
            c.flow.select_when_listed(path.to_string());
        }
    }
}

pub(super) fn copy_body(ids: &[String], folder: &str) -> Vec<u8> {
    serde_json::json!({ "op": "copy", "folder": folder, "ids": ids }).to_string().into_bytes()
}

impl Home {
    /// Whether the pictures of the folder open in Photos are others' to copy: in a drive I'm in or a
    /// folder shared with me. (Shared with me and Shared drives themselves: always.)
    pub(super) fn photos_of_others(&self, folder: &str) -> bool {
        self.accounts && (folder.starts_with('+') || self.shared_folders.iter().any(|t| under(folder, t)))
    }

    /// Tells Photos, each frame, whether it offers "Copy to my files" where it is now.
    pub(super) fn set_copy_offer(&mut self) {
        let here = match self.photos.shared_page() {
            Some(_) => self.accounts,
            None => self.photos.alb.tab == photos::albums::Tab::Photos && self.photo_folder().is_some_and(|f| self.photos_of_others(&f)),
        };
        self.photos.copy_offer = here && !self.photos.drive_viewer;
        self.photos.bin_asks = self.photos.copy_offer;
    }

    /// The top of my own files: the only place copies go.
    fn copy_root(&self) -> String {
        self.mine_root().unwrap_or(&self.space).to_string()
    }

    /// Asks which folder `want` is copied to, opened inside the one used last.
    pub(super) fn open_copy_window(&mut self, ctx: &egui::Context, want: Wanted) {
        use starbase_design::ui::move_file::MoveFlow;
        if want.ids.is_empty() || self.copies.window_open() {
            return;
        }
        let root = self.copy_root();
        let last = self.store.setting(LAST_FOLDER).filter(|f| under(f, &root) && self.folder(f).is_some());
        let title = match (want.pictures, want.names.get(&want.ids[0])) {
            (1, Some(name)) => format!("Copy \u{201c}{name}\u{201d}"),
            (1, None) => "Copy 1 picture".to_string(),
            (n, _) if want.ids.len() > n => {
                let t = starbase_design::ui::job_bar::thousands;
                format!("Copy {} pictures ({} files)", t(n), t(want.ids.len()))
            }
            (n, _) => format!("Copy {} pictures", starbase_design::ui::job_bar::thousands(n)),
        };
        let now_in = match self.photos.shared_page() {
            Some(p) => p.title().to_string(),
            None => self.photo_place_words(),
        };
        let places = vec![crate::folderpick::Place { id: root.clone(), label: "My files".into() }];
        let mut flow = MoveFlow::copy_into(&title, "photos:copy", places, &last.unwrap_or(root), &now_in);
        self.answer_move_browse(&mut flow, &[]);
        self.copies.chooser = Some(Chooser { want, flow, from_viewer: self.photos.viewer.is_some() });
        ctx.request_repaint();
    }

    /// The list of folders came in again: an open window shows it.
    pub(super) fn copy_window_listed(&mut self) {
        if let Some(mut c) = self.copies.chooser.take() {
            self.answer_move_browse(&mut c.flow, &[]);
            self.copies.chooser = Some(c);
        }
        // A folder may have been renamed or moved: the ended bars name it as it is now.
        self.copies.jobs.iter_mut().filter(|j| !j.running()).for_each(|j| j.look = true);
    }

    /// File id → name of the refused ones in a status that are in Drive's list here.
    fn refused_names(&self, v: &Json) -> HashMap<String, String> {
        let ids = v["failed"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str());
        ids.filter_map(|id| self.file(id)).map(|f| (f.id.clone(), f.name.clone())).collect()
    }

    /// The folder a status or list entry names, and how a bar calls it.
    fn copy_place(&self, v: &Json) -> Option<(String, String)> {
        let folder = v["folder"].as_str().filter(|f| !f.is_empty())?;
        Some((folder.to_string(), self.folder_label(folder)))
    }

    /// Others can open `folder`: by itself or by a folder it is in.
    fn others_can_open(&self, folder: &str) -> bool {
        let mut at = folder;
        loop {
            if matches!(self.access_of(at), crate::foldertree::Access::Shared(_)) {
                return true;
            }
            let up = parent_of(at);
            if up.is_empty() || up == at {
                return false;
            }
            at = up;
        }
    }

    /// The window that asks where.
    fn copy_window_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::move_file::MoveEvent;
        let Some(mut c) = self.copies.chooser.take() else { return };
        crate::input::note_modal(ctx);
        c.flow.note = self.others_can_open(&c.flow.target()).then(|| "Others can open this folder, so they will see the copies.".to_string());
        let (asked, targets) = c.flow.ui(ctx, theme::look(), true, &|n, col| crate::icons::icon_in(n, col));
        for (n, r) in targets {
            house::target(ctx, &n, r);
        }
        match asked {
            Some(MoveEvent::Browse) => {
                self.answer_move_browse(&mut c.flow, &[]);
                ctx.request_repaint();
            }
            Some(MoveEvent::Cancel) => return,
            Some(MoveEvent::NewFolder { parent }) => {
                let url = format!("api/folders?path={}&name=New%20folder", enc(&parent));
                call(&self.store, &self.inbox, ctx, Method::Post, url, None, |b| {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    Reply::MoveNewFolder(v["path"].as_str().unwrap_or("").to_string())
                });
            }
            Some(MoveEvent::Use { to, .. }) => return self.start_copy(ctx, c.want, &to, c.from_viewer),
            None => {}
        }
        self.copies.chooser = Some(c);
    }

    fn copy_call(&self, ctx: &egui::Context, method: Method, url: String, body: Option<Vec<u8>>, ask: CopyAsk) {
        call_any(&self.store, &self.inbox, ctx, method, url, body, move |r| {
            Reply::Copies(ask, r.map(|b| serde_json::from_slice(&b).unwrap_or_default()))
        });
    }

    fn start_copy(&mut self, ctx: &egui::Context, want: Wanted, folder: &str, from_viewer: bool) {
        self.store.set_setting(LAST_FOLDER, folder);
        self.copies.next += 1;
        let key = self.copies.next;
        // Ctrl+Z is about this from now on (it waits); what was done before it keeps its Undo when this is refused.
        let group = self.undo.start(String::new(), 1, false);
        let begun = Begun { group, ticked: (!from_viewer).then(|| self.photos.alb.selected.clone()) };
        self.copy_call(ctx, Method::Post, "api/files/batch".into(), Some(copy_body(&want.ids, folder)), CopyAsk::Started(key, begun));
        self.copies.jobs.push(CopyJob {
            key,
            folder: folder.to_string(),
            place: self.folder_label(folder),
            total: want.ids.len(),
            left_out: want.left_out,
            names: want.names,
            state: "running".into(),
            // Only "waiting" once the server says so.
            from_viewer,
            ..Default::default()
        });
        ctx.request_repaint();
    }

    /// The server answered the start of a copy, number `group` in Undo: it began (None), or `why` it may not have.
    fn copy_undo(&mut self, group: u64, answer: Result<(), Option<String>>, now: f64) {
        match answer {
            Ok(()) => self.undo.cannot(group, NO_UNDO.into()),
            Err(Some(why)) => self.undo.cannot(group, why),
            Err(None) => {}
        }
        self.undo.answered(group, None, now);
    }

    /// The server's list of my jobs (batch.rs asks for it when the page opens, and again after a lost
    /// answer): the copies among them that this page doesn't know yet.
    pub(super) fn copies_found(&mut self, ctx: &egui::Context, list: &Json) {
        let after_loss = self.copies.recheck.take().is_some();
        let maybe_left_out = after_loss && std::mem::take(&mut self.copies.lost_left_out);
        for v in list.as_array().into_iter().flatten().filter(|v| v["op"] == "copy") {
            let id = v["job"].as_str().unwrap_or("");
            let shown = v["state"] == "running" || v["to_show"] == true;
            if id.is_empty() {
                continue;
            }
            let (to, names) = (self.copy_place(v), self.refused_names(v));
            if let Some(j) = self.copies.by_id(id) {
                if j.answering {
                    continue;
                }
                if j.hidden && shown {
                    // The word that closed it never arrived: it is still open.
                    j.hidden = false;
                    j.take(v, to, &names);
                } else if j.hidden {
                    self.copies.drop_id(id);
                } else if j.answered_elsewhere(v) {
                    self.copy_answered_elsewhere(id, v, to);
                }
                continue;
            }
            if !shown {
                continue;
            }
            self.copies.next += 1;
            let folder = v["folder"].as_str().unwrap_or("").to_string();
            let mut job = CopyJob {
                key: self.copies.next,
                id: id.to_string(),
                place: if folder.is_empty() { "your files".into() } else { self.folder_label(&folder) },
                folder,
                reloaded: !after_loss,
                maybe_left_out,
                ..Default::default()
            };
            job.update(v, |id| self.file(id).map(|f| f.name.clone()));
            // It ended before this page was there: the lists were read after it.
            job.settled = !job.running();
            self.copies.jobs.push(job);
        }
        // Closed, and the server doesn't know it any more.
        self.copies.jobs.retain(|j| !j.hidden || j.answering);
        ctx.request_repaint();
    }

    /// Job `id` asks nothing any more: its bar says what its copy did, or goes when that is nothing.
    fn copy_answered_elsewhere(&mut self, id: &str, v: &Json, to: Option<(String, String)>) {
        let names = self.refused_names(v);
        let Some(j) = self.copies.by_id(id) else { return };
        j.take(v, to, &names);
        j.seen = true;
        let end = j.end();
        if end.copied + end.refused.len() + end.locked + end.left_out == 0 {
            self.copies.drop_id(id);
        }
    }

    /// The list of my jobs couldn't be read.
    pub(super) fn copies_not_found(&mut self, now: f64) {
        if self.copies.recheck.is_some() {
            self.copies.recheck = Some(now + ASK_AGAIN);
        }
    }

    /// An answer about a copy.
    pub(super) fn copies_reply(&mut self, ctx: &egui::Context, ask: CopyAsk, r: Result<Json, (u16, String)>) {
        let now = ctx.input(|i| i.time);
        match (ask, r) {
            (CopyAsk::Started(key, begun), Ok(v)) => {
                self.copy_undo(begun.group, Ok(()), now);
                // Ticks changed meanwhile are for something else.
                if begun.ticked.is_some_and(|t| t == self.photos.alb.selected) {
                    self.photos.clear_selection();
                }
                let id = v["job"].as_str().unwrap_or("").to_string();
                // The list of my jobs may have come first and shown it already: this one knows the names.
                self.copies.jobs.retain(|j| j.key == key || j.id != id);
                let Some(j) = self.copies.jobs.iter_mut().find(|j| j.key == key) else { return };
                j.id = id.clone();
                j.total = v["total"].as_u64().map_or(j.total, |n| n as usize);
                j.in_photos = v["in_photos"] == true;
                j.next_poll = now + POLL_EVERY / 2.0;
                if j.cancelling {
                    self.copy_call(ctx, Method::Post, format!("api/files/batch/{id}/cancel"), None, CopyAsk::Cancel(id));
                }
            }
            (CopyAsk::Started(key, begun), Err((status, e))) => {
                let at = self.copies.jobs.iter().position(|j| j.key == key);
                let job = at.map(|at| self.copies.jobs.remove(at)).unwrap_or_default();
                if undo::lost(status) {
                    self.copies.lost_left_out |= job.left_out > 0;
                    self.copying_unknown(begun.group, &job.place, now);
                } else {
                    self.copy_undo(begun.group, Err(None), now);
                    self.error = Some(e);
                }
            }
            (CopyAsk::Status(id), Ok(v)) => {
                let (to, names) = (self.copy_place(&v), self.refused_names(&v));
                let Some(j) = self.copies.by_id(&id) else { return };
                j.polling = false;
                if j.running() {
                    j.next_poll = now + POLL_EVERY;
                    j.update(&v, |id| names.get(id).cloned());
                    j.moved_to(to);
                } else if j.answered_elsewhere(&v) {
                    self.copy_answered_elsewhere(&id, &v, to);
                } else if !j.answering && v["state"].as_str().is_some_and(|s| s != j.state) {
                    // A stopped one goes on, or was cancelled in another tab.
                    j.take(&v, to, &names);
                } else {
                    j.moved_to(to);
                }
            }
            (CopyAsk::Status(id), Err((404, _))) => {
                let Some(j) = self.copies.by_id(&id) else { return };
                if !j.running() {
                    j.polling = false;
                    return;
                }
                let words = format!("The server no longer knows how this copy ended. Look in {} to see what is there.", j.place);
                self.copies.drop_id(&id);
                self.error = Some(words);
                self.refresh(ctx);
            }
            (CopyAsk::Status(id), Err(_)) => {
                if let Some(j) = self.copies.by_id(&id) {
                    j.polling = false;
                    j.next_poll = now + POLL_EVERY * 3.0;
                }
            }
            (CopyAsk::Open(id, folder, in_photos), r) => {
                let now_at = r.ok().and_then(|v| Some((self.copy_place(&v)?, v["in_photos"] == true)));
                if let (Some((to, _)), Some(j)) = (&now_at, self.copies.by_id(&id)) {
                    j.moved_to(Some(to.clone()));
                }
                let (folder, in_photos) = now_at.map_or((folder, in_photos), |((f, _), shown)| (f, shown));
                // Under a name this page hasn't listed yet it opens as soon as the list has it.
                if self.folder(&folder).is_none() {
                    self.refresh(ctx);
                }
                self.open_copies_folder(ctx, &folder, in_photos);
            }
            // "It has already finished": the next status says how.
            (CopyAsk::Cancel(_), Ok(_) | Err((409, _))) => {}
            (CopyAsk::Cancel(id), Err((_, e))) => {
                if let Some(j) = self.copies.by_id(&id).filter(|j| j.running()) {
                    j.cancelling = false;
                    self.error = Some(e);
                }
            }
            (CopyAsk::Closed(id), Ok(_) | Err((404, _))) => self.copies.drop_id(&id),
            // It went on and finished before the ×: its bar comes back and says how.
            (CopyAsk::Closed(id), Err((409, _))) => {
                if let Some(j) = self.copies.by_id(&id) {
                    (j.hidden, j.answering, j.settled) = (false, false, false);
                    (j.state, j.stop, j.until, j.next_poll) = ("running".into(), None, None, now);
                }
            }
            (CopyAsk::Again(id, group), Ok(v)) => {
                self.copy_undo(group, Ok(()), now);
                let new = v["job"].as_str().unwrap_or("").to_string();
                self.copies.jobs.retain(|j| j.id == id || j.id != new);
                // Also when its bar was closed meanwhile: these are being copied now, on a bar with Cancel.
                let Some(j) = self.copies.by_id(&id) else { return };
                let before = CopyEnd { there: 0, ..j.end() };
                *j = CopyJob {
                    key: j.key,
                    id: new,
                    folder: j.folder.clone(),
                    place: j.place.clone(),
                    total: v["total"].as_u64().map_or(j.there.len(), |n| n as usize),
                    in_photos: j.in_photos,
                    names: std::mem::take(&mut j.names),
                    state: "running".into(),
                    before: Some(Box::new(before)),
                    from_viewer: j.from_viewer,
                    next_poll: now + POLL_EVERY / 2.0,
                    ..Default::default()
                };
            }
            (CopyAsk::Skip(id), Ok(v)) => {
                if let Some(j) = self.copies.by_id(&id) {
                    if j.hidden {
                        return self.copies.drop_id(&id);
                    }
                    // How many is the server's word, not what was clicked.
                    j.skipped = v["skipped"].as_u64().unwrap_or(0) as usize;
                    j.there.clear();
                    (j.answering, j.seen, j.until) = (false, true, None);
                }
            }
            // Answered in another tab, or the server forgot it: nothing is left to ask here.
            (CopyAsk::Skip(id), Err((404 | 409, e))) => {
                if self.copies.by_id(&id).is_some_and(|j| !j.hidden) {
                    self.error = Some(e);
                }
                self.copies.drop_id(&id);
            }
            (CopyAsk::Again(id, group), Err((404 | 409, e))) => {
                self.copy_undo(group, Err(None), now);
                self.copies.drop_id(&id);
                self.error = Some(e);
            }
            (CopyAsk::Again(id, group), Err((status, e))) => {
                let lost = undo::lost(status);
                let place = self.copies.by_id(&id).map_or_else(|| "your files".into(), |j| j.place.clone());
                self.copy_answer_failed(&id, lost, e, now);
                if lost {
                    self.copying_unknown(group, &place, now);
                } else {
                    self.copy_undo(group, Err(None), now);
                }
            }
            (CopyAsk::Skip(id) | CopyAsk::Closed(id), Err((status, e))) => self.copy_answer_failed(&id, undo::lost(status), e, now),
        }
        ctx.request_repaint();
    }

    /// The answer to a start or a "Copy anyway" (number `group` in Undo) into `place` was lost. The server may have begun
    /// it all the same: then its bar comes back, unless it has ended by then; so the words say where to look.
    fn copying_unknown(&mut self, group: u64, place: &str, now: f64) {
        let words = format!("The connection was lost, so it isn't known whether copying began. Look in {place}.");
        self.copies.recheck = Some(now + 1.0);
        self.copy_undo(group, Err(Some(words.clone())), now);
        self.error = Some(words);
    }

    /// An answer about job `id` was refused, or (`lost`) nobody knows whether the server had it: then its list says so,
    /// and a closed bar stays away until it has.
    fn copy_answer_failed(&mut self, id: &str, lost: bool, e: String, now: f64) {
        let Some(j) = self.copies.by_id(id) else { return };
        j.answering = false;
        j.hidden &= lost;
        if lost {
            self.copies.recheck = Some(now + 1.0);
        }
        self.error = Some(e);
    }

    /// Answers for the pictures of job `id` that were there already.
    fn answer_there(&mut self, ctx: &egui::Context, id: &str, again: bool) {
        let Some(j) = self.copies.by_id(id).filter(|j| !j.answering) else { return };
        j.answering = true;
        let body = serde_json::json!({ "again": again }).to_string().into_bytes();
        let ask = if again { CopyAsk::Again(id.to_string(), self.undo.start(String::new(), 1, false)) } else { CopyAsk::Skip(id.to_string()) };
        self.copy_call(ctx, Method::Post, format!("api/files/batch/{id}/there"), Some(body), ask);
    }

    /// Asks after the running copies, and settles each once when it has ended: the lists show the copies.
    fn copies_follow(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if self.copies.recheck.is_some_and(|t| now >= t) {
            // Kept until an answer comes (`copies_found`).
            self.copies.recheck = Some(f64::INFINITY);
            self.batch.checked = false;
        }
        let mut poll = Vec::new();
        for j in self.copies.jobs.iter_mut().filter(|j| j.running() && !j.id.is_empty() && !j.polling && now >= j.next_poll) {
            j.polling = true;
            poll.push(j.id.clone());
        }
        for j in self.copies.jobs.iter_mut().filter(|j| j.look && !j.running() && !j.hidden && !j.polling && !j.id.is_empty()) {
            (j.look, j.polling) = (false, true);
            poll.push(j.id.clone());
        }
        for id in poll {
            self.copy_call(ctx, Method::Get, format!("api/files/batch/{id}"), None, CopyAsk::Status(id));
        }
        let mut into = Vec::new();
        for j in self.copies.jobs.iter_mut().filter(|j| !j.running() && !j.settled) {
            j.settled = true;
            if j.copied > 0 {
                into.push(j.folder.clone());
            }
        }
        if !into.is_empty() {
            self.copies.recount = RECOUNT.map(|s| now + s).to_vec();
            self.refresh(ctx);
            self.reload_access(ctx);
            // Photos lists again only a folder that shows them: anything else would lose its place for nothing (and a
            // click made just then).
            let folders = self.photos.on && self.photos.alb.tab == photos::albums::Tab::Photos;
            if let Some(f) = self.photos.folder.clone().filter(|f| folders && into.iter().any(|to| under(to, f))) {
                self.photos.relist_until = now + photos::PASTE_RELIST_FOR;
                self.photos.months.fresh = true;
                self.photos.list(ctx, &self.store, &f);
            }
        }
        let due = self.copies.recount.len();
        self.copies.recount.retain(|t| now < *t);
        // Numbers that were never read are read when Photos needs them.
        if self.copies.recount.len() < due && self.photos.counts.is_some() {
            self.photos.recount(ctx, &self.store);
        }
        if !self.copies.recount.is_empty()
            || self.copies.jobs.iter().any(|j| j.running() || j.until.is_some())
            || self.copies.recheck.is_some_and(f64::is_finite)
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    /// The bars, the window that asks where and the question, over everything else on the page. An open
    /// picture covers the page: over it only the copies begun from it are told.
    pub(super) fn copies_ui(&mut self, ctx: &egui::Context, page: egui::Rect) {
        self.copies_follow(ctx);
        let over = self.photos.viewer.is_some();
        self.copy_run_bar(ctx, page, over);
        self.copy_end_bar(ctx, page, over);
        self.copy_window_ui(ctx);
        self.copy_question_ui(ctx);
    }

    /// Draws one bar above those drawn already. Also: whether the mouse is on it.
    fn copy_bar(&self, ctx: &egui::Context, page: egui::Rect, over: bool, id: &str, bar: &JobBar) -> (starbase_design::ui::JobBarOut, bool) {
        let at = egui::pos2(
            page.left() + starbase_design::ui::job_bar::JOB_BAR_INSET,
            ctx.content_rect().bottom() - starbase_design::ui::message_bar::MESSAGE_BAR_MARGIN,
        );
        let out = starbase_design::ui::job_bar_above(ctx, id, at, starbase_design::ui::job_bar_width(page.width()), bar);
        // A click on the open picture brings that to the front.
        if over && !self.copies.window_open() {
            ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(id)));
        }
        let mut hovered = false;
        if let Some(r) = out.bar {
            house::target(ctx, id, r);
            hovered = ctx.pointer_hover_pos().is_some_and(|p| r.contains(p));
        }
        if let Some(r) = out.close {
            house::target(ctx, &format!("{id}:close"), r);
        }
        (out, hovered)
    }

    fn cancel_copy(&mut self, ctx: &egui::Context, key: u64) {
        let Some(j) = self.copies.jobs.iter_mut().find(|j| j.key == key && !j.cancelling) else { return };
        j.cancelling = true;
        let id = j.id.clone();
        // No id yet: the answer to the start sends it.
        if !id.is_empty() {
            self.copy_call(ctx, Method::Post, format!("api/files/batch/{id}/cancel"), None, CopyAsk::Cancel(id));
        }
    }

    /// The copies on their way: one bar, or one card with a line for each.
    fn copy_run_bar(&mut self, ctx: &egui::Context, page: egui::Rect, over: bool) {
        let app = if self.photos.on { "Photos" } else { "Drive" };
        let runs: Vec<(u64, CopyRun)> =
            self.copies.jobs.iter().filter(|j| j.running() && (j.from_viewer || !over)).map(|j| (j.key, j.run())).collect();
        let bar = match runs.as_slice() {
            [] => return,
            [(_, one)] => copy_words::copy_run_words(one, app),
            many => copy_words::copy_runs_words(&many.iter().map(|(_, r)| r.clone()).collect::<Vec<_>>()),
        };
        let (out, _) = self.copy_bar(ctx, page, over, "copy-bar", &bar);
        if let Some(r) = out.action {
            house::target(ctx, "copy-bar:cancel", r);
        }
        for (n, r) in &out.row_actions {
            house::target(ctx, &format!("copy-bar:cancel{n}"), *r);
        }
        let clicked = if out.action_clicked { Some(0) } else { out.row_clicked };
        if let Some((key, _)) = clicked.and_then(|n| runs.get(n)) {
            self.cancel_copy(ctx, *key);
        }
    }

    /// The copy that ended first and whose bar is still up; the next one's comes after it.
    fn copy_end_bar(&mut self, ctx: &egui::Context, page: egui::Rect, over: bool) {
        let now = ctx.input(|i| i.time);
        let Some(at) = self.copies.jobs.iter().position(|j| !j.running() && !j.hidden && (j.from_viewer || !over)) else { return };
        let end = self.copies.jobs[at].end();
        let bar = copy_words::copy_end_words(&end);
        let (out, hovered) = self.copy_bar(ctx, page, over, "copied-bar", &bar);
        let job = &mut self.copies.jobs[at];
        let (key, id, folder) = (job.key, job.id.clone(), job.folder.clone());
        let until = job.until.get_or_insert_with(|| starbase_design::ui::Message::new(now, "copied-bar", "", Some("Open folder")).until);
        if hovered {
            *until = until.max(now + 1.0);
        }
        let gone = !bar.close && now >= *until;
        let asks = bar.action.as_deref() == Some(copy_words::CHOOSE);
        if let Some(r) = out.action {
            house::target(ctx, if asks { "copied-bar:choose" } else { "copied-bar:open" }, r);
        }
        if out.closed {
            // Seen: it doesn't come back with the next page load. Nothing more is copied, or (an answer on its way
            // may be "Copy anyway") what is copied has its bar.
            self.copies.asking.take_if(|a| *a == id);
            let job = &mut self.copies.jobs[at];
            job.hidden = true;
            if job.answering {
                // That answer decides.
            } else if job.seen {
                self.copies.drop_id(&id);
            } else if job.stop == Some(CopyStop::Stalled) {
                job.answering = true;
                self.copy_call(ctx, Method::Post, format!("api/files/batch/{id}/cancel"), None, CopyAsk::Closed(id));
            } else {
                self.answer_there(ctx, &id, false);
            }
        } else if out.action_clicked && asks {
            if !self.copies.jobs[at].answering {
                self.copies.asking = Some(id);
            }
        } else if out.action_clicked {
            // The folder may have another name by now.
            self.copy_call(ctx, Method::Get, format!("api/files/batch/{id}"), None, CopyAsk::Open(id, folder, end.in_photos));
        } else if gone {
            self.copies.jobs.retain(|j| j.key != key);
            ctx.request_repaint();
        }
    }

    /// The question about the pictures that were there already (from the bar's Choose).
    fn copy_question_ui(&mut self, ctx: &egui::Context) {
        let Some(id) = self.copies.asking.clone() else { return };
        let Some((end, there)) = self.copies.by_id(&id).filter(|j| j.asks()).map(|j| (j.end(), j.there.clone())) else {
            self.copies.asking = None;
            return;
        };
        crate::input::note_modal(ctx);
        let (answer, rects) = copy_words::copy_question(ctx, theme::look(), &end, &there);
        for (r, name) in rects.iter().zip(["copy-there:again", "copy-there:skip"]) {
            house::target(ctx, name, *r);
        }
        match answer {
            CopyAnswer::Open => return,
            CopyAnswer::Again => self.answer_there(ctx, &id, true),
            CopyAnswer::Skip => self.answer_there(ctx, &id, false),
            CopyAnswer::Later => {}
        }
        self.copies.asking = None;
        ctx.request_repaint();
    }

    /// The bar's "Open folder": in Photos when Photos shows the folder, else in Drive.
    fn open_copies_folder(&mut self, ctx: &egui::Context, folder: &str, in_photos: bool) {
        self.photos.viewer = None;
        if self.photos.on && in_photos {
            return self.photo_open_tree_folder(ctx, folder);
        }
        if self.photos.on {
            #[cfg(target_arch = "wasm32")]
            self.switch_workspace(ctx, header::Workspace::Drive);
            #[cfg(not(target_arch = "wasm32"))]
            self.photos.set_on(&self.store, false);
        }
        self.navigate(View::Mine(folder.to_string()));
        ctx.request_repaint();
    }

    /// The tests' and the test hook's look at the bars: (running, ended) as (title, detail, action).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn copies_state(&self) -> Json {
        let bar = |b: JobBar| {
            serde_json::json!({ "title": b.title, "detail": b.detail, "action": b.action, "close": b.close,
            "refused": b.refused.iter().map(|(n, w)| format!("{n}: {w}")).collect::<Vec<_>>() })
        };
        let runs = self.copies.jobs.iter().filter(|j| j.running()).map(|j| bar(copy_words::copy_run_words(&j.run(), "Photos")));
        let ended = self.copies.jobs.iter().filter(|j| !j.running() && !j.hidden).map(|j| bar(copy_words::copy_end_words(&j.end())));
        serde_json::json!({
            "running": runs.collect::<Vec<_>>(),
            "ended": ended.collect::<Vec<_>>(),
            "asking": self.copies.asking.is_some(),
            "window": self.copies.chooser.as_ref().map(|c| serde_json::json!({ "in": c.flow.target(), "note": c.flow.note })),
        })
    }
}

#[cfg(test)]
#[path = "photo_copy_tests.rs"]
mod tests;

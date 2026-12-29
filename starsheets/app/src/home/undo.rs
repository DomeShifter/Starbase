//! Undo in the Drive (to-do 3 row 16): moving, renaming, New folder and Move to bin can be undone
//! with Ctrl+Z or the "Undo" in the note that shows after a move or a delete, as in Google Drive.
//!
//! Every undo is a new request to the server that says what it expects to find, so it never
//! guesses: the item must still be where the action left it (`from=` for files, the folder's path
//! for folders), the old name must still be free where it goes back to (`as=` / `exact=1`: no
//! "name (2)"), a new folder is only binned while it is still empty (`if_empty=1`), and a binned
//! item comes back only to exactly where it was (`expect=&exact=1`). The server's usual access
//! checks apply too. When something has changed since, nothing is touched and the note says why.
//!
//! One press on Undo belongs to ONE action (card 539). Every action gets its number when the person
//! does it, also when it takes many requests or a job on the server, and stays open until all of it
//! is answered. Undo is for the newest number: when that one is still open, Undo waits for it (and
//! says so), whatever else is done or ends meanwhile, and never turns to the action before it.

use super::*;

/// The most actions kept for Ctrl+Z.
const KEEP: usize = 30;

/// Works out an action's step from the server's answer (None: it did nothing).
pub(super) type Then = Box<dyn FnOnce(&Json) -> Option<Step>>;

/// One thing done to one item, and so how to undo it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// A file moved or renamed: `id` is now at path `now`, it was at `was`.
    File { id: String, was: String, now: String },
    /// A folder moved or renamed from `was` to `now`; `id` (the server's, "" on this computer)
    /// makes sure an undo moves this folder, not another that has taken its name since.
    Folder { id: String, was: String, now: String },
    /// A folder made with New folder.
    Made { path: String },
    /// Something moved to the bin: its name in the bin, and where it was. `id`: a file's, for the picture shown after
    /// the undo ("" for a folder). `space`: whose Bin, "" for my own; the server is asked by `id` only there.
    Binned { bin: String, original: String, id: String, space: String },
    /// Photos: a picture's star was turned `on` (undo: back to the other).
    Star { id: String, on: bool },
    /// Photos: these pictures were added to an album (undo: take them out again).
    AlbumAdd { album: String, ids: Vec<String> },
    /// Photos: these pictures were taken out of an album (undo: put them back).
    AlbumRemove { album: String, ids: Vec<String> },
    /// Photos: a picture was turned a quarter to the left (or right); undo: the other way.
    Rotate { id: String, left: bool },
    /// A sharing change made in Drive's panel (card 236): `body` posted to `url` puts it back.
    Share { url: String, body: String },
    /// Many files binned as one job (card 189): undone as
    /// one restore job on the job bar (batch.rs), not request by request. `elsewhere`: how many went
    /// to someone else's Bin in a way only that person can restore them from.
    Batch { items: Vec<super::batch::Back>, elsewhere: usize },
    /// Many files moved as one job: the server's own `undo` item for each (folder, from, as); undone as one move job.
    BatchMove { items: Vec<Json> },
}

impl Step {
    /// The request that undoes this step, checked by the server (see the top of this file).
    pub(super) fn undo_request(&self) -> (Method, String, Option<Vec<u8>>) {
        let files = |ids: &[String]| Some(serde_json::json!({ "files": ids }).to_string().into_bytes());
        match self {
            Step::Star { id, on } => (Method::Post, format!("api/files/{id}/star"), Some(format!("{{\"on\":{}}}", !on).into_bytes())),
            Step::Rotate { id, left } => (Method::Post, format!("api/photos/rotate/{id}"), Some(rotate_body(!left))),
            Step::Share { url, body } => (Method::Post, url.clone(), Some(body.clone().into_bytes())),
            Step::Batch { items, .. } => (Method::Post, "api/files/batch".into(), Some(super::batch::restore_body(items))),
            Step::BatchMove { items } => (Method::Post, "api/files/batch".into(), Some(super::batch::unmove_body(items))),
            Step::AlbumAdd { album, ids } => {
                (Method::Post, format!("api/photos/albums/{}/remove", crate::home::photos::albums::album_path(album)), files(ids))
            }
            // `undo`: the server puts back what it wrote down when they were taken out, who had added each one too.
            Step::AlbumRemove { album, ids } => (
                Method::Post,
                format!("api/photos/albums/{}/add", crate::home::photos::albums::album_path(album)),
                Some(serde_json::json!({ "files": ids, "undo": true }).to_string().into_bytes()),
            ),
            _ => {
                let (m, u) = self.drive_request();
                (m, u, None)
            }
        }
    }

    /// The Drive steps' requests (no body).
    fn drive_request(&self) -> (Method, String) {
        let (was_parent, was_name) = (|p: &str| parent_of(p).to_string(), |p: &str| name_of(p).to_string());
        match self {
            Step::File { id, was, now } if parent_of(was) == parent_of(now) => {
                (Method::Post, format!("api/files/{id}/rename?name={}&from={}&exact=1", enc(&was_name(was)), enc(now)))
            }
            Step::File { id, was, now } => {
                (Method::Post, format!("api/files/{id}/move?folder={}&from={}&as={}", enc(&was_parent(was)), enc(now), enc(&was_name(was))))
            }
            Step::Folder { id, was, now } if parent_of(was) == parent_of(now) => {
                (Method::Post, format!("api/folders/rename?path={}&name={}&exact=1{}", enc(now), enc(&was_name(was)), id_q(id)))
            }
            Step::Folder { id, was, now } => {
                (Method::Post, format!("api/folders/move?path={}&to={}&as={}{}", enc(now), enc(&was_parent(was)), enc(&was_name(was)), id_q(id)))
            }
            Step::Made { path } => (Method::Delete, format!("api/folders?path={}&if_empty=1", enc(path))),
            Step::Binned { bin, original, id, space } => {
                let theirs = if space.is_empty() { String::new() } else { format!("&space={}&id={}", enc(space), enc(id)) };
                (Method::Post, format!("api/bin/restore?name={}&expect={}&exact=1{theirs}", enc(bin), enc(original)))
            }
            Step::Star { .. }
            | Step::AlbumAdd { .. }
            | Step::AlbumRemove { .. }
            | Step::Rotate { .. }
            | Step::Share { .. }
            | Step::Batch { .. }
            | Step::BatchMove { .. } => {
                unreachable!("they have a body: see undo_request")
            }
        }
    }

    /// The pictures that come back where they were shown when this is undone.
    fn puts_back(&self) -> Vec<String> {
        match self {
            Step::Binned { id, .. } => vec![id.clone()],
            Step::AlbumRemove { ids, .. } => ids.clone(),
            _ => Vec::new(),
        }
    }

    /// Where the item is now (for the message when it can't be found there).
    fn label(&self) -> String {
        match self {
            Step::File { now, .. } | Step::Folder { now, .. } => name_of(now).to_string(),
            Step::Made { path } => name_of(path).to_string(),
            Step::Binned { original, .. } => name_of(original).to_string(),
            Step::Star { .. } => "the star".into(),
            Step::AlbumAdd { .. } | Step::AlbumRemove { .. } => "the album".into(),
            Step::Rotate { .. } => "the picture".into(),
            Step::Share { .. } => "the sharing".into(),
            Step::Batch { items, .. } => format!("{} items", items.len()),
            Step::BatchMove { items } => format!("{} items", items.len()),
        }
    }
}

/// What Ctrl+Z says of an action it has no way back for, before the reason.
const NO_WAY: &str = "That can't be undone from here.";

/// No connection, or no word from the server itself: that isn't a refusal, the change may have been made.
pub(super) fn lost(status: u16) -> bool {
    matches!(status, 0 | 500 | 502 | 504)
}

/// The status [`super::call_any`] gives an answer that isn't the server's (511: a network's sign-in page). Nothing was done.
pub(super) const NOT_OURS: u16 = 511;

/// The body of a rotate request.
pub(super) fn rotate_body(left: bool) -> Vec<u8> {
    format!("{{\"dir\":\"{}\"}}", if left { "left" } else { "right" }).into_bytes()
}

/// `&id=…` for a folder's undo, when the server gave its id.
pub(super) fn id_q(id: &str) -> String {
    if id.is_empty() { String::new() } else { format!("&id={}", enc(id)) }
}

/// What the person did in one go (one drag of three files is one action).
#[derive(Clone, Debug)]
pub(super) struct Action {
    /// None: it can't be undone from here, or how it ended isn't known. It keeps its place all the
    /// same: Ctrl+Z says so (`label`) and only the next one goes on to the action before.
    pub(super) steps: Vec<Step>,
    /// "Moved to Reports", "Renamed", …
    pub(super) label: String,
    pub(super) serial: u64,
}

impl Action {
    /// Its undo is a job on the job bar, which shows one job at a time.
    pub(super) fn is_job(&self) -> bool {
        matches!(self.steps.as_slice(), [Step::Batch { .. } | Step::BatchMove { .. }])
    }
}

/// An action whose requests haven't all been answered yet.
pub(super) struct Waiting {
    label: String,
    left: usize,
    steps: Vec<Step>,
    /// Show the note with Undo when it's done (moves and deletes, as in Google Drive).
    note: bool,
    /// The naming of a folder just made: it becomes part of that New folder's undo.
    naming: bool,
    /// How many of `left` the server carries out as a job of their own (bigmove.rs).
    jobs: usize,
    /// How many requests the action had, and the items the server refused: (name, why).
    total: usize,
    stayed: Vec<(String, String)>,
    /// Something was (or may have been) done that nothing here can undo: what to say then.
    cannot: Option<String>,
}

/// When a note said at `now` hides: the shared message bar's own timer (4 s, 8 s with a button).
fn bar_until(now: f64, button: bool) -> f64 {
    starbase_design::ui::Message::new(now, "drive", "", button.then_some("Undo")).until
}

/// The note at the bottom: what was done, and Undo for the action `serial` while it's the last.
pub(super) struct Note {
    pub(super) text: String,
    serial: Option<u64>,
    until: f64,
    /// The locked pictures these words are about ([`Undo::say_left_out`]).
    left_out: u64,
    /// Said while the page is still opening, when it can stand still for a second or two.
    opening: bool,
}

/// What is said about `n` locked pictures a copy left out (card 518).
pub(super) fn left_out_words(n: u64) -> String {
    match n {
        1 => "1 locked picture was left out. It stays in Locked.".into(),
        n => format!("{n} locked pictures were left out. They stay in Locked."),
    }
}

#[derive(Default)]
pub(super) struct Undo {
    pub(super) done: Vec<Action>,
    pub(super) waiting: HashMap<u64, Waiting>,
    /// Requests of the undo running now still to be answered, and what went wrong so far.
    pub(super) undoing: Option<(usize, Vec<String>, String)>,
    /// That undo's action, and the pictures it puts back (none for a job).
    puts_back: (u64, Vec<String>),
    /// The same action with the steps a page before the server answered: they are still to be undone.
    again: Option<Action>,
    pub(super) note: Option<Note>,
    /// `note` was said since the last look (see [`Home::newest_message`]).
    fresh: bool,
    next: u64,
    /// Card 271: Undo was asked while the last change was still being answered; it runs once
    /// that is done (never dropped silently). Card 539: the numbers of the actions it was asked for.
    pub(super) queued: Vec<u64>,
    /// Photos' own number of an action -> its number here.
    begun: HashMap<u64, u64>,
    /// Every item of the last action was refused: what to tell the person (taken by the host).
    pub(super) all_stayed: Option<String>,
}

/// What an Undo request can do right now.
#[derive(Debug)]
pub(super) enum Ask {
    /// Still working on the last change: Undo is queued and the note says so.
    Queued,
    Nothing,
    Take(Action),
}

impl Undo {
    /// Starts an action of `count` requests; each answer comes back as `Reply::Did(group, …)`.
    pub(super) fn start(&mut self, label: String, count: usize, note: bool) -> u64 {
        self.next += 1;
        self.waiting.insert(
            self.next,
            Waiting { label, left: count, steps: Vec::new(), note, naming: false, total: count, stayed: Vec::new(), jobs: 0, cannot: None },
        );
        self.next
    }

    pub(super) fn start_naming(&mut self) -> u64 {
        let g = self.start(String::new(), 1, false);
        if let Some(w) = self.waiting.get_mut(&g) {
            w.naming = true;
        }
        g
    }

    /// The server refused item `name` of action `group` (`why` is its own words): it stayed where it was.
    pub(super) fn stayed(&mut self, group: u64, name: &str, why: &str) {
        if let Some(w) = self.waiting.get_mut(&group) {
            w.stayed.push((name.to_string(), why.to_string()));
        }
    }

    /// Whether `group` has more than one request (its refusals are summed up at the end, not one by one).
    pub(super) fn is_many(&self, group: u64) -> bool {
        self.waiting.get(&group).is_some_and(|w| w.total > 1)
    }

    /// Part of action `group` can't be undone from here, or its answer was lost: Ctrl+Z says `why`,
    /// after undoing the rest if there is any, and is not for an older action.
    pub(super) fn cannot(&mut self, group: u64, why: String) {
        if let Some(w) = self.waiting.get_mut(&group) {
            w.cannot = Some(why);
        }
    }

    /// The person did something Undo has no way back for (a copy, a Restore).
    pub(super) fn for_good(&mut self, why: &str) {
        self.next += 1;
        self.keep(Action { steps: Vec::new(), label: format!("{NO_WAY} {why}"), serial: self.next });
    }

    /// One request of action `group` answered (`step`: what it did, None if it failed or did nothing).
    pub(super) fn answered(&mut self, group: u64, step: Option<Step>, now: f64) {
        let Some(w) = self.waiting.get_mut(&group) else { return };
        w.left = w.left.saturating_sub(1);
        if let Some(s) = step {
            w.steps.push(s);
        }
        if w.left > 0 {
            return;
        }
        let w = self.waiting.remove(&group).expect("there");
        if w.naming {
            // The New folder's own name: undoing it removes the folder (as it is named now).
            let made = self.done.iter_mut().rev().find(|a| a.serial < group && matches!(a.steps.as_slice(), [Step::Made { .. }]));
            let of = made.as_ref().map(|a| a.serial);
            if let (Some(Step::Folder { was, now: named, .. }), Some(made)) = (w.steps.first(), made)
                && made.steps == [Step::Made { path: was.clone() }]
            {
                made.steps = vec![Step::Made { path: named.clone() }];
            }
            // An Undo asked while the name was on its way is for that New folder.
            match (self.queued.iter().position(|q| *q == group), of) {
                (Some(k), Some(of)) => self.queued[k] = of,
                (Some(_), None) => self.nothing_there(group, now),
                _ => {}
            }
            return;
        }
        let summary = (!w.stayed.is_empty() && w.total > 1).then(|| {
            let list: Vec<String> = w.stayed.iter().map(|(n, why)| format!("{n} ({})", why.trim_end_matches('.'))).collect();
            format!(
                "Moved {} of {}. Stayed where {}: {}",
                w.total - w.stayed.len(),
                w.total,
                if w.stayed.len() == 1 { "it was" } else { "they were" },
                list.join("; ")
            )
        });
        if w.steps.is_empty() {
            self.all_stayed = summary;
            match w.cannot {
                Some(why) => self.keep(Action { steps: Vec::new(), label: format!("{NO_WAY} {why}"), serial: group }),
                None => self.nothing_there(group, now),
            }
            return;
        }
        let serial = group;
        let label = w.cannot.map_or_else(|| w.label.clone(), |why| format!("{}, but not all of it. {why}", w.label));
        self.keep(Action { steps: w.steps, label, serial });
        // A move that ran as a job has its own bar with Undo: no second message.
        if w.note && (w.jobs == 0 || summary.is_some()) {
            self.note =
                Some(Note { text: summary.unwrap_or(w.label), serial: Some(serial), until: bar_until(now, true), left_out: 0, opening: false });
            self.fresh = true;
        }
    }

    /// An action that ran as a job has ended: `step` undoes what it did (None: nothing that can be).
    pub(super) fn job_ended(&mut self, group: u64, label: String, step: Option<Step>, now: f64) {
        if let Some(w) = self.waiting.get_mut(&group) {
            w.label = label;
        }
        self.answered(group, step, now);
    }

    /// One request of `group` is carried out by the server as a job: the action stays open until it ends.
    pub(super) fn runs_as_job(&mut self, group: u64) {
        if let Some(w) = self.waiting.get_mut(&group) {
            w.jobs += 1;
        }
    }

    /// Whether everything of `group` is answered but what the server still works on as a job.
    pub(super) fn only_jobs_left(&self, group: u64) -> bool {
        self.waiting.get(&group).is_none_or(|w| w.left <= w.jobs)
    }

    /// Keeps a done action, in the order in which they were BEGUN: a long job that ends later is still
    /// older than what was done while it ran.
    fn keep(&mut self, a: Action) {
        let at = self.done.partition_point(|x| x.serial < a.serial);
        self.done.insert(at, a);
        if self.done.len() > KEEP
            && let Some(k) = self.done.iter().position(|a| !self.queued.contains(&a.serial))
        {
            self.done.remove(k);
        }
    }

    /// An action whose undo could not begin: nothing was undone, so it can be asked for again.
    pub(super) fn put_back(&mut self, a: Action) {
        self.keep(a);
    }

    /// [`Self::put_back`], with its Undo beside it on the bar again.
    fn offer(&mut self, a: Action, now: f64) {
        self.note = Some(Note { text: a.label.clone(), serial: Some(a.serial), until: bar_until(now, true), left_out: 0, opening: false });
        self.fresh = true;
        self.keep(a);
    }

    /// Action `group` did nothing that can be undone. An Undo that waited for it ends here; it is
    /// never passed on to the action before.
    fn nothing_there(&mut self, group: u64, now: f64) {
        let n = self.queued.len();
        self.queued.retain(|q| *q != group);
        if self.queued.len() < n {
            self.say("That change left nothing to undo.".into(), now);
        }
    }

    /// Photos began an action under its own number `token`; [`Self::ended`] closes it.
    pub(super) fn begins(&mut self, token: u64) {
        let g = self.start(String::new(), 1, false);
        self.known_as(token, g);
    }

    /// Photos calls action `group` by its own number `token`.
    pub(super) fn known_as(&mut self, token: u64, group: u64) {
        self.begun.retain(|_, g| self.waiting.contains_key(g) || self.done.iter().any(|a| a.serial == *g));
        self.begun.insert(token, group);
    }

    /// The action Photos calls `token`.
    pub(super) fn of(&self, token: u64) -> Option<u64> {
        self.begun.get(&token).copied()
    }

    /// The answer to (part of) Photos' action `token` was lost: `look` says where to see what happened.
    pub(super) fn lost_answer(&mut self, token: u64, look: &str) {
        if let Some(g) = self.of(token) {
            self.cannot(g, format!("It isn't known how that ended: look {look}."));
        }
    }

    /// Photos' action `token` is answered: its steps (none: it did nothing).
    pub(super) fn ended(&mut self, token: u64, label: String, steps: Vec<Step>, now: f64) {
        let Some(g) = self.of(token) else { return };
        if let Some(w) = self.waiting.get_mut(&g) {
            w.label = label;
            w.steps = steps;
        }
        self.answered(g, None, now);
    }

    /// An action that is already done (its steps known): kept for Ctrl+Z; the caller shows its own note.
    pub(super) fn record(&mut self, label: String, steps: Vec<Step>) -> Option<u64> {
        if steps.is_empty() {
            return None;
        }
        self.next += 1;
        self.keep(Action { steps, label, serial: self.next });
        Some(self.next)
    }

    /// A New folder, undone by removing it while it's empty.
    pub(super) fn made(&mut self, path: String) {
        self.next += 1;
        self.keep(Action { steps: vec![Step::Made { path }], label: "New folder".into(), serial: self.next });
    }

    /// The person's last action, done or still open.
    pub(super) fn newest(&self) -> Option<u64> {
        self.done.last().map(|a| a.serial).max(self.waiting.keys().max().copied())
    }

    /// Ctrl+Z (`which` None: the person's last action) or the Undo button of action `which`: the
    /// action to undo now, or queue it while it is still being answered or another undo runs (the
    /// note says it follows), or nothing to undo. `bar_busy`: a job is on the job bar.
    pub(super) fn ask(&mut self, now: f64, which: Option<u64>, bar_busy: bool) -> Ask {
        if let Some(serial) = which.or_else(|| self.newest()) {
            if !self.free(serial, bar_busy) {
                // Pressed again while it waits: still the same press.
                if !self.queued.contains(&serial) {
                    self.queued.push(serial);
                }
                self.say("Undo follows as soon as the last change is done\u{2026}".into(), now);
                return Ask::Queued;
            }
            if let Some(a) = self.take(serial) {
                return Ask::Take(a);
            }
        }
        self.say("Nothing to undo.".into(), now);
        Ask::Nothing
    }

    /// Whether action `serial` can be undone now.
    fn free(&self, serial: u64, bar_busy: bool) -> bool {
        let needs_bar = || self.done.iter().any(|a| a.serial == serial && a.is_job());
        self.undoing.is_none() && !self.waiting.contains_key(&serial) && !(bar_busy && needs_bar())
    }

    fn take(&mut self, serial: u64) -> Option<Action> {
        self.queued.retain(|q| *q != serial);
        let at = self.done.iter().position(|a| a.serial == serial)?;
        self.note = None;
        Some(self.done.remove(at))
    }

    /// A queued Undo whose wait is over: its action, once.
    pub(super) fn due(&mut self, bar_busy: bool) -> Option<Action> {
        let serial = self.queued.iter().copied().find(|q| self.free(*q, bar_busy))?;
        self.take(serial)
    }

    pub(super) fn say(&mut self, text: String, now: f64) {
        self.note = Some(Note { text, serial: None, until: bar_until(now, false), left_out: 0, opening: false });
        self.fresh = true;
    }

    /// A copy left out `n` of the person's own locked pictures. Added to what is still being said about
    /// other copies, and it stays until it is closed: who misses it may delete the original.
    pub(super) fn say_left_out(&mut self, n: u64) {
        if n == 0 {
            return;
        }
        let left_out = n + self.note.as_ref().map_or(0, |note| note.left_out);
        self.note = Some(Note { text: left_out_words(left_out), serial: None, until: f64::INFINITY, left_out, opening: false });
        self.fresh = true;
    }
}

impl Home {
    /// Ctrl+Z: undoes the last action (all of its items), newest step first.
    pub(super) fn undo(&mut self, ctx: &egui::Context) {
        self.undo_one(ctx, None);
    }

    /// Ctrl+Z (None), or the Undo button beside the words about action `which`.
    pub(super) fn undo_one(&mut self, ctx: &egui::Context, which: Option<u64>) {
        // The question of an undo that was asked for is still being got ready: the same press.
        if self.moves.drive_move.is_some() {
            return;
        }
        let now = ctx.input(|i| i.time);
        let busy = self.job_running();
        match self.undo.ask(now, which, busy) {
            Ask::Take(action) => self.undo_action(ctx, action),
            Ask::Nothing if self.job_of_another_tab() => {
                self.undo.say("To put those back, use Undo on the bar when it has finished.".into(), now);
            }
            _ => {}
        }
    }

    /// Runs an Undo that had to wait, once it can (each frame).
    pub(super) fn undo_due(&mut self, ctx: &egui::Context) {
        let busy = self.job_running();
        if self.moves.drive_move.is_none()
            && let Some(action) = self.undo.due(busy)
        {
            self.undo_action(ctx, action);
        }
    }

    fn undo_action(&mut self, ctx: &egui::Context, action: Action) {
        if action.steps.is_empty() {
            return self.undo.say(action.label, ctx.input(|i| i.time));
        }
        // Undo of a move OUT of a drive moves it back IN: the same warning and the server's own
        // list of who loses access come first (card 303 D8); unreadable = Undo does nothing.
        if let Some((drive, froms)) = self.undo_into_drive(&action) {
            let to = format!("+{drive}");
            return self.ask_drive(ctx, vec![Item::Folder(froms[0].as_str().into())], Vec::new(), &to, drive, froms, Some(action));
        }
        self.run_undo(ctx, action)
    }

    /// The drive an Undo puts things back into, and where they are now (None: not a move back in).
    fn undo_into_drive(&self, action: &Action) -> Option<(String, Vec<String>)> {
        let mut drive: Option<String> = None;
        let mut froms = Vec::new();
        for step in &action.steps {
            let (now, was) = match step {
                Step::File { now, was, .. } | Step::Folder { now, was, .. } => (now.clone(), was.clone()),
                Step::BatchMove { items } => {
                    for it in items {
                        let (f, from) = (it["folder"].as_str().unwrap_or(""), it["from"].as_str().unwrap_or(""));
                        if let Some(d) = super::drives::drive_id_of(f).filter(|d| super::drives::drive_id_of(from) != Some(*d)) {
                            drive = Some(d.to_string());
                            froms.push(from.to_string());
                        }
                    }
                    continue;
                }
                _ => continue,
            };
            if let Some(d) = super::drives::drive_id_of(&was).filter(|d| super::drives::drive_id_of(&now) != Some(*d)) {
                drive = Some(d.to_string());
                froms.push(now);
            }
        }
        drive.map(|d| (d, froms))
    }

    /// The undo itself, after any question has been answered.
    pub(super) fn run_undo(&mut self, ctx: &egui::Context, action: Action) {
        // A big Bin or Move (card 189): one job, followed on the job bar.
        if action.is_job() {
            return self.undo_as_job(ctx, action);
        }
        self.undo.again = Some(Action { steps: Vec::new(), label: action.label.clone(), serial: action.serial });
        self.undo.undoing = Some((action.steps.len(), Vec::new(), action.label));
        self.undo.puts_back = (action.serial, action.steps.iter().flat_map(Step::puts_back).collect());
        for step in action.steps.into_iter().rev() {
            let (method, url, body) = step.undo_request();
            let label = step.label();
            let turned = if let Step::Rotate { id, .. } = &step { Some(id.clone()) } else { None };
            // Undo of a big move: the same move the other way, which is a job too (bigmove.rs).
            let start = match &step {
                Step::File { id, was, now } | Step::Folder { id, was, now } => Some(bigmove::BigStart {
                    kind: starbase_design::ui::BigKind::Back,
                    name: name_of(was).to_string(),
                    to: self.folder_label(parent_of(now)),
                    was: now.clone(),
                    now: was.clone(),
                    is_dir: matches!(step, Step::Folder { .. }),
                    file_id: id.clone(),
                    url: url.clone(),
                    group: None,
                }),
                _ => None,
            };
            call_any(&self.store, &self.inbox, ctx, method, url, body, move |r| {
                if let (Some(start), Ok(b)) = (start, &r)
                    && let Ok(v) = serde_json::from_slice::<serde_json::Value>(b)
                    && v["moving"] == true
                {
                    return Reply::Moving(start, v);
                }
                if matches!(r, Err((NOT_OURS, _))) {
                    return Reply::NotUndone(step);
                }
                // A turned picture's new thumbnail version, so the grid and viewer redraw it.
                Reply::Undone(
                    r.map(|b| {
                        turned.map(|id| {
                            (id, serde_json::from_slice::<serde_json::Value>(&b).ok().and_then(|v| v["thumb_v"].as_str().map(str::to_string)))
                        })
                    })
                    .map_err(|(status, msg)| match status {
                        404 => format!("\u{201c}{label}\u{201d} isn't where it was left any more, so it was left as it is."),
                        _ => msg,
                    }),
                )
            });
        }
    }

    /// One undo request answered.
    pub(super) fn undone(&mut self, ctx: &egui::Context, r: Result<Option<(String, Option<String>)>, String>) {
        let refused = match r {
            Ok(turned) => {
                if let Some((id, v)) = turned {
                    self.photos.edited(&id, v);
                }
                None
            }
            Err(e) => Some(e),
        };
        self.undo_part(ctx, refused, false);
    }

    /// A page before the server answered `step`: it wasn't undone, and Undo is offered again for it.
    pub(super) fn not_undone(&mut self, ctx: &egui::Context, step: Step) {
        if let Some(a) = self.undo.again.as_mut() {
            a.steps.push(step);
        }
        self.undo_part(ctx, Some(format!("{FOREIGN}.")), false);
    }

    /// One part of the undo is answered: done, refused, or carried out by the server `as_job` (its
    /// own bar tells how that goes, so nothing is called undone yet).
    pub(super) fn undo_part(&mut self, ctx: &egui::Context, refused: Option<String>, as_job: bool) {
        let now = ctx.input(|i| i.time);
        let Some((left, errors, label)) = self.undo.undoing.as_mut() else { return };
        *left -= 1;
        if let Some(e) = refused.filter(|e| !errors.contains(e)) {
            errors.push(e);
        }
        if as_job {
            label.clear();
        }
        if *left > 0 {
            return;
        }
        let (_, errors, label) = self.undo.undoing.take().expect("there");
        let (serial, back) = std::mem::take(&mut self.undo.puts_back);
        if let Some(a) = self.undo.again.take().filter(|a| !a.steps.is_empty()) {
            self.undo.offer(a, now);
        }
        if errors.is_empty() {
            self.photos.undone(serial, &back);
            if !label.is_empty() {
                self.undo.say(format!("Undone: {label}"), now);
            }
        } else {
            self.error = Some(format!("Couldn't undo all of it: {}", errors.join(" ")));
        }
        self.refresh(ctx);
        // A bin or restore undone in Photos: list the grid again, as Pasted does, and keep listing
        // a short while: the server indexes the restored pictures after it answers (card 181 row 12).
        if self.photos.on && self.photos.folder.is_some() {
            self.photos.relist_until = now + photos::PASTE_RELIST_FOR;
            // Pictures this undo put back may be ones the timeline's months were told to keep out.
            self.photos.months.fresh = true;
            if !self.photos.person_files_changed(ctx, &self.store, true) {
                self.photos.list_here(ctx, &self.store);
            }
        }
    }

    /// Before Photos is drawn: this note and Photos' own share one spot, so the older one goes when
    /// a newer one is said (card 607). Its action stays on Ctrl+Z.
    pub(super) fn newest_message(&mut self) {
        if !self.photos.on {
            return;
        }
        let photos = std::mem::take(&mut self.photos.pick.fresh);
        if std::mem::take(&mut self.undo.fresh) {
            self.photos.pick.note = None;
        } else if photos {
            self.undo.note = None;
        }
        self.photos.pick.wait = self.undo.note.is_some();
    }

    /// The note at the bottom left, as Google Drive's: "Moved to X   Undo".
    pub(super) fn note_ui(&mut self, ctx: &egui::Context) {
        // Both have the same place: what went wrong comes first, the note after it.
        if self.big.message.is_some() {
            return;
        }
        let Some(note) = self.undo.note.as_mut() else { return };
        if note.opening {
            // Drawn five times a second while it shows: a longer gap is a page that stood still, not time to read.
            note.until += (f64::from(ctx.input(|i| i.unstable_dt)) - 0.25).max(0.0);
        }
        let can_undo = note.serial.is_some() && self.undo.done.last().map(|a| a.serial) == note.serial;
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: note.text.clone(),
            action: can_undo.then(|| "Undo".to_string()),
            owner: "drive".into(),
            until: note.until,
        });
        let out = starbase_design::ui::message_bar(ctx, crate::theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            let which = note.serial;
            if let Some(serial) = which {
                self.photos.undo_asked(serial, None);
            }
            self.undo_one(ctx, which);
        } else if out.closed || msg.is_none() {
            self.undo.note = None;
        } else if let (Some(n), Some(m)) = (self.undo.note.as_mut(), msg) {
            n.until = m.until;
        }
    }

    /// Card 639: Move to bin in Sheets or Docs leads here; say what went. With an Undo only for a file out of this
    /// person's own Drive (or without accounts): in somebody else's, the server may refuse it.
    pub(super) fn say_binned(&mut self, ctx: &egui::Context) {
        let Some(b) = self.binned.take() else { return };
        let text = b.note();
        let own = b.space.is_empty() || b.space == self.space;
        let step = (own && !b.bin.is_empty()).then_some(Step::Binned { bin: b.bin, original: b.original, id: b.id, space: String::new() });
        let serial = self.undo.record("Moved to bin".into(), step.into_iter().collect());
        self.undo.note = Some(Note { text, serial, until: bar_until(ctx.input(|i| i.time), serial.is_some()), left_out: 0, opening: true });
        ctx.request_repaint();
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn note_text(&self) -> Option<&str> {
        self.undo.note.as_ref().map(|n| n.text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_undo_asked_while_busy_is_queued_visibly_and_runs_once_free() {
        // Card 271: Undo clicked while the last change is still being answered used to say
        // "Still working" under a bar that had just closed, and then did nothing.
        let mut u = Undo::default();
        u.made("me/N".into());
        let g = u.start("Move".into(), 1, true);
        assert!(matches!(u.ask(1.0, None, false), Ask::Queued));
        assert_eq!(u.queued, [g]);
        assert!(u.note.as_ref().is_some_and(|n| n.text.starts_with("Undo follows")));
        assert!(u.due(false).is_none(), "not while the change is still out");
        u.answered(g, Some(Step::File { id: "f".into(), was: "me/a".into(), now: "me/B/a".into() }), 1.5);
        assert!(u.due(false).is_some_and(|a| a.label == "Move"), "runs once the change is done, for that change (card 539)");
        assert!(u.due(false).is_none(), "and only once");
        assert!(matches!(u.ask(2.0, None, false), Ask::Take(a) if a.label == "New folder"));
        assert!(matches!(u.ask(3.0, None, false), Ask::Nothing));
    }

    #[test]
    fn card539_an_undo_of_a_change_that_did_nothing_ends_there() {
        let mut u = Undo::default();
        u.made("me/N".into());
        let g = u.start("Move".into(), 1, true);
        assert!(matches!(u.ask(1.0, None, false), Ask::Queued));
        u.answered(g, None, 2.0);
        assert!(u.due(false).is_none() && u.queued.is_empty(), "not passed on to the New folder");
        assert_eq!(u.note.as_ref().map(|n| n.text.as_str()), Some("That change left nothing to undo."));
        assert!(matches!(u.ask(3.0, None, false), Ask::Take(a) if a.label == "New folder"), "the next press is for that");
    }

    #[test]
    fn card539_what_cannot_be_undone_keeps_its_place() {
        let mut u = Undo::default();
        u.made("me/N".into());
        let g = u.start("Delete".into(), 2, true);
        u.cannot(g, "No way back.".into());
        u.answered(g, None, 1.0);
        u.answered(g, None, 1.0);
        u.for_good("Copied.");
        for why in ["Copied.", "No way back."] {
            assert!(matches!(u.ask(2.0, None, false), Ask::Take(a) if a.steps.is_empty() && a.label == format!("{NO_WAY} {why}")));
        }
        assert!(matches!(u.ask(3.0, None, false), Ask::Take(a) if a.label == "New folder"));
        // One part that can be undone: then that part is, and the rest is said.
        let g = u.start("Delete".into(), 2, true);
        u.cannot(g, "No way back.".into());
        u.answered(g, None, 4.0);
        u.answered(g, Some(Step::Made { path: "me/M".into() }), 4.0);
        assert!(matches!(u.ask(5.0, None, false), Ask::Take(a) if a.steps.len() == 1 && a.label == "Delete, but not all of it. No way back."));
    }

    #[test]
    fn card539_undo_while_a_new_folder_is_being_named_removes_that_folder() {
        for named in [true, false] {
            let mut u = Undo::default();
            u.made("me/New folder".into());
            let n = u.start_naming();
            assert!(matches!(u.ask(1.0, None, false), Ask::Queued));
            let step = Step::Folder { id: String::new(), was: "me/New folder".into(), now: "me/Plans".into() };
            u.answered(n, named.then_some(step), 2.0);
            let path = if named { "me/Plans" } else { "me/New folder" };
            assert_eq!(u.due(false).map(|a| a.steps), Some(vec![Step::Made { path: path.into() }]));
        }
    }

    /// The job bar shows one job: the undo of a big delete waits while another job is on it.
    #[test]
    fn card539_undo_of_a_job_waits_while_another_job_is_on_the_bar() {
        let mut u = Undo::default();
        let step = Step::Batch { items: vec![super::super::batch::Back::mine("a.txt", "ada/a.txt")], elsewhere: 0 };
        let g = u.record("30 items moved to the Bin".into(), vec![step]);
        assert!(matches!(u.ask(0.0, None, true), Ask::Queued));
        assert!(u.due(true).is_none());
        assert_eq!(u.due(false).map(|a| a.serial), g);
    }

    #[test]
    fn card539_a_full_list_keeps_the_action_an_undo_waits_for() {
        let mut u = Undo::default();
        let g = u.start("Big".into(), 1, false);
        assert!(matches!(u.ask(1.0, None, false), Ask::Queued));
        for i in 0..KEEP {
            u.made(format!("me/{i}"));
        }
        u.answered(g, Some(Step::Batch { items: vec![super::super::batch::Back::mine("a", "me/a")], elsewhere: 0 }), 2.0);
        assert_eq!(u.done.len(), KEEP);
        assert!(u.due(true).is_none(), "the job bar shows another job: it waits for that too");
        assert!(u.due(false).is_some_and(|a| a.label == "Big"));
    }

    #[test]
    fn each_step_is_undone_by_a_checked_request() {
        let req = |s: Step| s.undo_request().1;
        let (_, u, b) = (Step::Rotate { id: "p1".into(), left: true }).undo_request();
        assert_eq!((u.as_str(), b.as_deref()), ("api/photos/rotate/p1", Some(&b"{\"dir\":\"right\"}"[..])));
        let (_, u, b) = (Step::Star { id: "f1".into(), on: true }).undo_request();
        assert_eq!((u.as_str(), b), ("api/files/f1/star", Some(b"{\"on\":false}".to_vec())));
        let (_, u, b) = (Step::AlbumAdd { album: "a1".into(), ids: vec!["x".into()] }).undo_request();
        assert_eq!((u.as_str(), b), ("api/photos/albums/a1/remove", Some(b"{\"files\":[\"x\"]}".to_vec())));
        let (_, u, b) = (Step::AlbumRemove { album: "a1".into(), ids: vec!["x".into()] }).undo_request();
        let b: serde_json::Value = serde_json::from_slice(&b.unwrap()).unwrap();
        assert_eq!((u.as_str(), b), ("api/photos/albums/a1/add", serde_json::json!({"files": ["x"], "undo": true})));
        let moved = Step::File { id: "f1".into(), was: "me/A/a.xlsx".into(), now: "me/B/a (2).xlsx".into() };
        assert_eq!(req(moved), "api/files/f1/move?folder=me%2FA&from=me%2FB%2Fa%20(2).xlsx&as=a.xlsx");
        let renamed = Step::File { id: "f1".into(), was: "me/A/a.xlsx".into(), now: "me/A/b.xlsx".into() };
        assert_eq!(req(renamed), "api/files/f1/rename?name=a.xlsx&from=me%2FA%2Fb.xlsx&exact=1");
        let folder = |id: &str, was: &str, now: &str| Step::Folder { id: id.into(), was: was.into(), now: now.into() };
        assert_eq!(req(folder("d7", "me/X", "me/B/X")), "api/folders/move?path=me%2FB%2FX&to=me&as=X&id=d7");
        assert_eq!(req(folder("", "me/X", "me/Y")), "api/folders/rename?path=me%2FY&name=X&exact=1");
        assert_eq!(Step::Made { path: "me/N".into() }.undo_request(), (Method::Delete, "api/folders?path=me%2FN&if_empty=1".into(), None));
        assert_eq!(
            req(Step::Binned { bin: "a.xlsx".into(), original: "me/A/a.xlsx".into(), id: "f1".into(), space: String::new() }),
            "api/bin/restore?name=a.xlsx&expect=me%2FA%2Fa.xlsx&exact=1"
        );
        assert_eq!(
            req(Step::Binned { bin: "a.jpg".into(), original: "ann/A/a.jpg".into(), id: "f1".into(), space: "ann".into() }),
            "api/bin/restore?name=a.jpg&expect=ann%2FA%2Fa.jpg&exact=1&space=ann&id=f1"
        );
    }

    #[test]
    fn an_action_is_kept_once_all_its_items_are_answered() {
        let mut u = Undo::default();
        let g = u.start("Moved to B".into(), 2, true);
        u.answered(g, Some(Step::Folder { id: String::new(), was: "A".into(), now: "B/A".into() }), 0.0);
        assert!(u.done.is_empty() && u.note.is_none(), "one item still on its way");
        u.answered(g, None, 0.0);
        assert_eq!(u.done.len(), 1);
        assert_eq!(u.note.as_ref().map(|n| n.text.as_str()), Some("Moved to B"));
        // A New folder and its naming are one action: undoing it removes the named folder.
        u.made("me/New folder".into());
        let n = u.start_naming();
        u.answered(n, Some(Step::Folder { id: String::new(), was: "me/New folder".into(), now: "me/Plans".into() }), 0.0);
        assert_eq!(u.done.len(), 2);
        assert_eq!(u.done[1].steps, [Step::Made { path: "me/Plans".into() }]);
        // Nothing done (every item failed): nothing to undo.
        let g = u.start("Moved to C".into(), 1, true);
        u.answered(g, None, 0.0);
        assert_eq!(u.done.len(), 2);
    }
}

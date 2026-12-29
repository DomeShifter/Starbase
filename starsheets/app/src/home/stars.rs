//! Card 364: a star in Drive changes its row at once and reads nothing again: not the file list,
//! not the storage total. The page keeps, for each item starred here, what the person wants and what
//! the server is known to have:
//! - One request per item is out at a time, so two quick clicks can't overtake each other; when its
//!   answer comes, a newer click that the server doesn't have yet is sent.
//! - A list that was asked for before the answer came may be older than the star: the star is put
//!   back over it ([`Home::stars_over`]).
//! - A refused star goes back, unless the person clicked again since. No answer at all is not a no:
//!   the star goes back too, but the list is asked for once, and it decides.

use super::*;

/// One item's star, kept from its first click on.
struct Star {
    /// The item as it was when last clicked.
    item: Item,
    /// What the person wants, and so what the row shows.
    on: bool,
    /// The number of the click that said so.
    click: u64,
    /// What the server has, as far as is known.
    saved: bool,
    /// The click whose request is out.
    out: Option<u64>,
    /// When its last answer came (see `Stars::answers`).
    answered: u64,
}

#[derive(Default)]
pub(super) struct Stars {
    /// By [`file_key`] or [`folder_key`].
    kept: HashMap<String, Star>,
    clicks: u64,
    /// Counts the answers other than a no. A list remembers the count of the moment it was asked for: a star
    /// answered after that may be missing in it.
    pub(super) answers: u64,
    /// A row's star changed since the last [`Home::stars_shown`].
    changed: bool,
    /// The stars that went back (key, name, why) and the names of those without an answer: told in
    /// one message, when no request is out any more.
    refused: Vec<(String, String, String)>,
    unknown: Vec<(String, String)>,
    /// The message about those without an answer, for [`Home::with_unknown_stars`].
    said: Option<String>,
}

fn file_key(id: &str) -> String {
    format!("f:{id}")
}

/// By the server's id, so a rename in between is still the same folder; by path where there is none.
fn folder_key(id: &str, path: &str) -> String {
    format!("d:{}", if id.is_empty() { path } else { id })
}

fn key_of(item: &Item) -> String {
    match item {
        Item::File(id) => file_key(id),
        Item::Folder(d) => folder_key(d.id(), d),
    }
}

/// "“Trip”" or "3 items", for the message.
fn whose<'a>(names: impl ExactSizeIterator<Item = &'a String>) -> String {
    let (n, mut names) = (names.len(), names);
    match names.next() {
        Some(name) if n == 1 && !name.is_empty() => format!("\u{201c}{name}\u{201d}"),
        _ if n == 1 => "1 item".into(),
        _ => format!("{n} items"),
    }
}

impl Home {
    /// Stars (`on`) or unstars files and folders: the card menu and the folder tree's menu (card 229).
    pub(super) fn star(&mut self, ctx: &egui::Context, targets: &[Item], on: bool) {
        let mut send = Vec::new();
        for t in targets {
            // The folder as the list knows it now: with its id, also when only its path was given.
            let item = match t {
                Item::Folder(d) if d.id().is_empty() => Item::Folder(self.dir(d)),
                t => t.clone(),
            };
            let key = key_of(&item);
            let shown = self.star_row(&item).map(|at| match &item {
                Item::File(_) => self.files[at].starred,
                Item::Folder(_) => self.folders[at].starred,
            });
            let stars = &mut self.stars;
            stars.clicks += 1;
            stars.refused.retain(|(k, ..)| *k != key);
            stars.unknown.retain(|(k, _)| *k != key);
            let new = Star { item: item.clone(), on, click: 0, saved: !on, out: None, answered: 0 };
            let s = stars.kept.entry(key.clone()).or_insert(new);
            (s.item, s.on, s.click) = (item.clone(), on, stars.clicks);
            if s.out.is_none() {
                s.saved = shown.unwrap_or(!on);
                send.push(key);
            }
            self.show_star(&item, on);
        }
        self.stars_shown();
        for key in send {
            self.send_star(ctx, key);
        }
    }

    fn send_star(&mut self, ctx: &egui::Context, key: String) {
        let Some(item) = self.stars.kept.get(&key).map(|s| s.item.clone()) else { return };
        let url = match &item {
            Item::File(id) => format!("api/files/{id}/star"),
            // Where the folder is now: it may have been renamed since the click.
            Item::Folder(d) => format!("api/folders/star?path={}", enc(self.star_row(&item).map_or(d.as_str(), |at| &self.folders[at].path))),
        };
        let Some(s) = self.stars.kept.get_mut(&key) else { return };
        s.out = Some(s.click);
        let on = s.on;
        let body = Some(format!("{{\"on\":{on}}}").into_bytes());
        call_any(&self.store, &self.inbox, ctx, Method::Post, url, body, move |r| Reply::Starred(key, on, r.map(|_| ())));
    }

    /// The answer to the star `key` was asked to get (`asked`).
    pub(super) fn star_answered(&mut self, ctx: &egui::Context, key: String, asked: bool, r: Result<(), (u16, String)>) {
        // Nothing came from the server itself: the star may have been saved.
        let unknown = matches!(r, Err((0 | 502 | 504, _)));
        let Some(s) = self.stars.kept.get_mut(&key) else { return };
        let newer = s.out.take() != Some(s.click);
        // A refusal changed nothing on the server: a list asked for before it is still right.
        if r.is_ok() || unknown {
            self.stars.answers += 1;
            s.answered = self.stars.answers;
        }
        if r.is_ok() {
            s.saved = asked;
        }
        let (item, saved) = (s.item.clone(), s.saved);
        if newer {
            if unknown || s.on != saved {
                self.send_star(ctx, key);
            }
        } else if unknown {
            // Shown as before until the list says otherwise: it may not come either.
            s.on = saved;
            self.show_star(&item, saved);
            let name = self.label_of(&item);
            self.stars.unknown.push((key, name));
        } else if let Err((_, why)) = r {
            s.on = saved;
            self.show_star(&item, saved);
            let name = self.label_of(&item);
            self.stars.refused.push((key, name, why));
        }
        // Not known, or a folder that isn't where it was (renamed, gone): the list knows.
        if unknown || (matches!(item, Item::Folder(_)) && self.star_row(&item).is_none()) {
            self.relist_quiet(ctx);
        }
        if self.stars.kept.values().all(|s| s.out.is_none()) {
            self.say_stars();
        }
    }

    /// One message for all the stars that went back or got no answer.
    fn say_stars(&mut self) {
        let (refused, unknown) = (std::mem::take(&mut self.stars.refused), std::mem::take(&mut self.stars.unknown));
        // Without words it is "please sign in", which has a box of its own.
        if let Some((_, _, why)) = refused.iter().find(|(_, _, why)| !why.is_empty()) {
            self.error = Some(format!("Couldn't change the star of {}: {why}", whose(refused.iter().map(|(_, name, _)| name))));
        } else if !unknown.is_empty() {
            let said = format!("It isn't known whether the star of {} was saved.", whose(unknown.iter().map(|(_, name)| name)));
            self.stars.said = Some(said.clone());
            self.error = Some(said);
        }
    }

    /// The list that was to tell failed too (`e`): added to the message about the stars, not put in its place.
    pub(super) fn with_unknown_stars(&self, e: String) -> String {
        match &self.stars.said {
            Some(said) if !e.is_empty() && self.error.as_ref().is_some_and(|now| now.starts_with(said)) => format!("{said} {e}"),
            _ => e,
        }
    }

    /// Where the item is in the list (`files` or `folders`); None: the list doesn't have it (any more).
    fn star_row(&self, item: &Item) -> Option<usize> {
        let index = self.index();
        match item {
            Item::File(id) => {
                let same = |f: &FileRow| f.id == *id;
                let at = index.by_id.get(id.as_str()).copied().filter(|i| self.files.get(*i).is_some_and(same));
                at.or_else(|| self.files.iter().position(same))
            }
            Item::Folder(d) => {
                let same = |f: &FolderRow| if d.id().is_empty() { f.path == **d } else { f.id == d.id() };
                let at = index.by_path.get(d.as_str()).copied().filter(|i| self.folders.get(*i).is_some_and(same));
                at.or_else(|| self.folders.iter().position(same))
            }
        }
    }

    /// Shows the star of an item as `on`, in every view: they are all drawn from the list's rows.
    fn show_star(&mut self, item: &Item, on: bool) {
        let Some(at) = self.star_row(item) else { return };
        let star = if matches!(item, Item::File(_)) { &mut self.files[at].starred } else { &mut self.folders[at].starred };
        if std::mem::replace(star, on) == on {
            return;
        }
        self.stars.changed = true;
        // It leaves the Starred page, so it can't stay chosen there: Delete would reach it unseen.
        if !on && self.view == Some(View::Starred) && !self.searching() {
            let key = key_of(item);
            self.selected.retain(|i| key_of(i) != key);
            self.anchor.take_if(|i| key_of(i) == key);
        }
    }

    /// What is on screen is a kept copy of the rows: after a changed star it is made again
    /// (`listing_key`), once for all the stars of a click or of a frame's answers.
    pub(super) fn stars_shown(&mut self) {
        if std::mem::take(&mut self.stars.changed) {
            self.listing_gen += 1;
        }
    }

    /// Puts the stars given here over rows just read, where the list was asked for (`read_at`) before
    /// the server had answered the star.
    pub(super) fn stars_over(&mut self, read_at: u64, files: &mut [FileRow], folders: &mut [FolderRow]) {
        let kept = &mut self.stars.kept;
        if !kept.values().any(|s| s.out.is_some() || read_at < s.answered) {
            return;
        }
        let mut over = |key: String, row: &mut bool| {
            let Some(s) = kept.get_mut(&key) else { return };
            let older = read_at < s.answered;
            if s.out.is_some() && !older {
                // Newer than all that was answered: this is what a refusal goes back to.
                s.saved = *row;
            }
            if s.out.is_some() || older {
                *row = s.on;
            }
        };
        files.iter_mut().for_each(|f| over(file_key(&f.id), &mut f.starred));
        folders.iter_mut().for_each(|f| over(folder_key(&f.id, &f.path), &mut f.starred));
    }
}

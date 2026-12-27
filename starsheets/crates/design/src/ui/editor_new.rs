//! Card 293 S8: File > New inside an open Docs / Sheets file. The same popup as Drive's
//! ([`super::new_dialog`]) with "Opens in a new tab", Save in = the open file's folder, and no
//! network of its own: the editor sends [`EditorOut::Create`] to `POST api/new`, opens the answer in
//! the new tab, and tells the popup if it failed. The old `?new=1[&folder=F]` addresses (an empty
//! document made on first save) are redirected to Drive's `?new=<kind>&dir=F` ([`old_new_redirect`]).

use super::Look;
use super::folder_browse::{Ask, Folder, Place};
use super::new_dialog::{Choice, GIVE_UP_AFTER, NewAsk, NewEvent, NewKind, NewState, NewView, Phase, Purpose, new_dialog};
use egui::Color32;

/// What the editor knows about the folders (full paths, from its file listing) and the file names in them.
pub struct EditorListing<'a> {
    pub folders: &'a [String],
    /// (folder, file name) of every file listed.
    pub files: &'a [(String, String)],
}

/// What a frame of the popup asks of the editor.
#[derive(Debug, PartialEq)]
pub enum EditorOut {
    Nothing,
    /// Create pressed: `ask.folder` is the full folder path. Send it, open the tab.
    Create(NewAsk),
    Cancel,
}

pub struct EditorNew {
    pub state: NewState,
    choices: Vec<Choice>,
    root: String,
    /// A request is on its way (card 293 S9: one at a time). A Create pressed again after the popup
    /// gave up waiting is not sent a second time, or its blank tab would be left empty.
    in_flight: bool,
    /// The token of the last request handed to the host.
    sent: String,
    /// The person's own templates were added to the choices.
    offered: bool,
    /// The popup's controls by name and place, last frame: the host registers them for the test hook.
    pub targets: Vec<(String, egui::Rect)>,
}

/// The templates offered for `kind` (Blank is added by the popup).
pub fn choices(kind: NewKind) -> Vec<Choice> {
    use starbase_templates::Kind;
    let k = match kind {
        NewKind::Document => Kind::Document,
        NewKind::Spreadsheet => Kind::Spreadsheet,
        NewKind::Presentation => Kind::Presentation,
        NewKind::Board | NewKind::Notebook => return Vec::new(),
    };
    starbase_templates::of(k).map(|t| Choice::new(t.key, t.name, t.blurb)).collect()
}

fn under(path: &str, top: &str) -> bool {
    path == top || path.strip_prefix(top).is_some_and(|r| r.starts_with('/'))
}

impl EditorNew {
    /// The popup for `kind`, saving in `folder` (full path). `root` is the signed-in person's own
    /// folder ("" with sign-in off): My files.
    pub fn open(kind: NewKind, folder: &str, root: &str, token: &str) -> Self {
        let (place, at) = if root.is_empty() || under(folder, root) {
            (root.to_string(), folder.strip_prefix(root).unwrap_or(folder).trim_start_matches('/').to_string())
        } else {
            (String::new(), folder.to_string())
        };
        EditorNew {
            state: NewState::new(kind, &place, &at, token),
            choices: choices(kind),
            root: root.to_string(),
            in_flight: false,
            sent: String::new(),
            offered: false,
            targets: Vec::new(),
        }
    }

    /// File > Save as template (card 629) for the open file `id`: beside it when it is among this
    /// person's own files, else in My files.
    pub fn save_template(folder: &str, root: &str, token: &str, id: &str, file_name: &str) -> Self {
        let mut n = Self::open(NewKind::Document, if under(folder, root) || root.is_empty() { folder } else { root }, root, token);
        n.state = n.state.with_purpose(Purpose::SaveTemplate { key: Purpose::file_key(id) }, stem(file_name));
        n
    }

    /// New document from the open template `id`: in My files, never in the template's own folder,
    /// which others may see.
    pub fn from_template(root: &str, token: &str, id: &str, file_name: &str) -> Self {
        let name = stem(file_name);
        let mut n = Self::open(NewKind::Document, root, root, token);
        n.state = n.state.with_purpose(Purpose::From(Choice::new(&Purpose::file_key(id), name, "This template")), name);
        n
    }

    /// The person's own templates among `files` (id, folder, name), after the built-in ones. Once for
    /// each opening, so that no card moves under a choice already made.
    pub fn offer(&mut self, files: &[(String, String, String)]) {
        if std::mem::replace(&mut self.offered, true) || self.state.kind != NewKind::Document {
            return;
        }
        let ending = starbase_templates::names::TEMPLATE_ENDING;
        let mut own: Vec<&(String, String, String)> =
            files.iter().filter(|(_, f, n)| n.to_lowercase().ends_with(ending) && (self.root.is_empty() || under(f, &self.root))).collect();
        own.sort_by_key(|(id, _, n)| (n.to_lowercase(), id.clone()));
        self.choices.extend(own.into_iter().map(|(id, _, n)| Choice::new(&Purpose::file_key(id), stem(n), "Your template")));
    }

    /// Whether an answer to the request with `token` is for this popup (not for one closed before it).
    pub fn answers(&self, token: &str) -> bool {
        self.in_flight && self.sent == token
    }

    /// The host dropped the request before it was sent, as the open document was still being saved: say so; the
    /// button sends one again.
    pub fn not_sent(&mut self) {
        self.failed(self.state.purpose.still_saving());
    }

    pub fn full_folder(&self) -> String {
        join(&self.state.place, &self.state.folder)
    }

    /// The request failed: say so, keep everything.
    pub fn failed(&mut self, words: &str) {
        self.in_flight = false;
        self.state.failed(words);
    }

    fn places(&self) -> Vec<Place> {
        vec![Place { id: self.root.clone(), label: "My files".into() }]
    }

    fn answer(&mut self, ask: Ask, l: &EditorListing<'_>) {
        let Ask::Browse { place, at } = ask else { return };
        let full = join(&place, &at);
        let prefix = if full.is_empty() { String::new() } else { format!("{full}/") };
        let mut names: Vec<String> =
            l.folders.iter().filter_map(|f| f.strip_prefix(&prefix)).filter(|r| !r.is_empty() && !r.contains('/')).map(str::to_string).collect();
        names.sort_by_key(|n| n.to_lowercase());
        if let Some(b) = self.state.picker.as_mut() {
            b.set_folders(&place, &at, names.into_iter().map(Folder::named).collect());
        }
    }

    /// One frame. `dark` picks the look.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        icon: &dyn Fn(&str, Color32) -> Option<egui::Image<'static>>,
        l: &EditorListing<'_>,
    ) -> EditorOut {
        let now = ctx.input(|i| i.time);
        if let Phase::Creating { since } = self.state.phase {
            if now - since > GIVE_UP_AFTER {
                self.state.failed(self.state.purpose.offline());
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        let full = self.full_folder();
        let place_words = std::iter::once("My files".to_string())
            .chain(self.state.folder.split('/').filter(|s| !s.is_empty()).map(str::to_string))
            .collect::<Vec<_>>()
            .join(" \u{203a} ");
        let place_name =
            if self.state.folder.is_empty() { "My files".to_string() } else { self.state.folder.rsplit('/').next().unwrap_or("").to_string() };
        let taken: Vec<String> = l.files.iter().filter(|(f, _)| *f == full).map(|(_, n)| n.clone()).collect();
        let view = NewView {
            place_words: &place_words,
            place_name: &place_name,
            taken: &taken,
            view_only: None,
            fell_back_from: None,
            choices: &self.choices,
            new_tab: !matches!(self.state.purpose, Purpose::SaveTemplate { .. }),
        };
        let out = new_dialog(ctx, look, &mut self.state, &view, icon);
        self.targets = out.targets;
        let mut result = EditorOut::Nothing;
        for e in out.events {
            match e {
                NewEvent::Create(_) if self.in_flight => self.state.phase = Phase::Creating { since: now },
                NewEvent::Create(mut ask) => {
                    self.in_flight = true;
                    self.sent = ask.token.clone();
                    ask.folder = join(&ask.place, &ask.folder);
                    result = EditorOut::Create(ask);
                }
                NewEvent::Cancel => result = EditorOut::Cancel,
                NewEvent::Change => {
                    let ask = self.state.open_picker(self.places());
                    self.answer(ask, l);
                }
                NewEvent::Browse(ask) => self.answer(ask, l),
                NewEvent::NewFolder | NewEvent::Chosen { .. } | NewEvent::Picked(_) | NewEvent::NameEdited => {}
            }
        }
        result
    }
}

/// A file's name without its ending.
pub fn stem(file_name: &str) -> &str {
    file_name.rsplit_once('.').map_or(file_name, |(s, _)| s)
}

/// Who says the "Made … Open" bar.
pub const MADE_OWNER: &str = "new-file";

/// The browser blocked the new tab, but the file is made: the bar says so with an Open button
/// (a fresh click, which the browser allows to open the tab). `file_name` is the saved name.
pub fn say_made(ctx: &egui::Context, file_name: &str) {
    super::message_bar::say(ctx, MADE_OWNER, &format!("Made \u{201c}{}\u{201d}.", stem(file_name)), Some("Open"));
}

/// True once after that bar's Open was clicked.
pub fn made_open_clicked(ctx: &egui::Context) -> bool {
    super::message_bar::take_action(ctx, MADE_OWNER)
}

fn join(place: &str, at: &str) -> String {
    match (place.is_empty(), at.is_empty()) {
        (true, _) => at.to_string(),
        (_, true) => place.to_string(),
        _ => format!("{place}/{at}"),
    }
}

/// An old `?new=1[&folder=F]` address → the query Drive reads: `?new=<kind>[&dir=F]`. `None` when
/// the address is not an old New link (`new` absent, or already a kind).
pub fn old_new_redirect(search: &str, kind_api: &str) -> Option<String> {
    let mut new = None;
    let mut folder = String::new();
    for pair in search.trim_start_matches('?').split('&') {
        match pair.split_once('=').unwrap_or((pair, "")) {
            ("new", v) => new = Some(v.to_string()),
            ("folder", v) => folder = v.to_string(),
            _ => {}
        }
    }
    (new? == "1").then(|| if folder.is_empty() { format!("?new={kind_api}") } else { format!("?new={kind_api}&dir={folder}") })
}

#[cfg(test)]
#[path = "editor_new_tests.rs"]
mod tests;

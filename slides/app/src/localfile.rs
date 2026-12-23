//! The desktop program's presentation: a file on this computer, kept the way the browser's server
//! link keeps one on the Starbase server (server.rs), so the window (shell.rs) talks to either
//! through the same [`Drive`](crate::shell::Drive). Adapted from StarDocs' localfile.rs.
//!
//! - Open: `starslides FILE`, File › Open… (the system's file dialog), or Open recent.
//! - Save: by itself a couple of seconds after the last change, back to the same file, written
//!   to a temporary file beside it and renamed over it, so a crash never leaves half a file.
//!   Always a PowerPoint file (.pptx): a new presentation is "Untitled presentation.pptx" from
//!   the start, never DeckCraft's own `.deckcraft`, and a `.deckcraft` save is refused.
//! - Changed elsewhere (another program saved the file since we read or wrote it, spotted by its
//!   modification time and size): the file is never overwritten. This version is kept as a new
//!   file beside it, "<name> (conflicted copy).pptx", and the window carries on with that copy.
//! - A new presentation is made in `~/Documents/Starbase` on its first save.
//! - Recent files are listed in the data folder (`$XDG_DATA_HOME/starbase/slides-recent.json`).
//!
//! Where the bytes go is a [`Store`]: [`LocalFile`], or a presentation on a Starbase server this
//! computer is connected to (serverfile.rs, `starslides --server-file <id>`), behind the same
//! [`Link`].

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::SystemTime;

use deckcraft_ui_egui::{Services, SlideApp};
use starbase_design::elsewhere::{Elsewhere, Open, not_open};
use starbase_design::own_doc::{ANOTHER_TYPE, NOT_THIS_WINDOW, ONE_IN_WINDOW, Own, READ_AGAIN, Turn, same_type};

use crate::shell::{Drive as _, Saved};

/// How long the presentation must sit unchanged before it saves by itself (milliseconds).
const QUIET_MS: f64 = 2000.0;
/// How long after a failed save it is tried again (milliseconds).
const RETRY_MS: f64 = 15_000.0;
/// How long a message stays in the title row (milliseconds).
const NOTICE_MS: f64 = 20_000.0;
/// Most files kept in the recent list.
const MAX_RECENT: usize = 10;
/// The file types Open offers.
pub const SLIDE_EXTS: &[&str] = &["pptx", "potx", "ppsx"];
/// A new presentation's name.
pub const NEW_NAME: &str = "Untitled presentation.pptx";

/// Why a write didn't happen.
#[derive(Debug, PartialEq)]
pub enum WriteError {
    /// Someone else changed the file since we last read or wrote it: never overwrite it.
    ChangedElsewhere,
    Other(String),
}

/// Where a presentation's bytes live: a file on this computer ([`LocalFile`]) or a Starbase
/// server (serverfile.rs). The [`Link`] does the rest (when to save, the copy rule).
pub trait Store {
    /// The file's name ("Plan.pptx"); empty before a new presentation's first save.
    fn name(&self) -> String;
    /// Where it is, for the recent list; `None` before the first save, or on a server.
    fn location(&self) -> Option<PathBuf>;
    /// Reads the presentation and remembers its version.
    fn read(&mut self) -> Result<Vec<u8>, String>;
    /// Writes over the version last read or written. A new presentation is created under `name`
    /// (made unique) on its first write.
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), WriteError>;
    /// Writes `bytes` as a new file called `name` (made unique) beside this one, and carries on
    /// with that file.
    fn keep_copy(&mut self, name: &str, bytes: &[u8]) -> Result<(), String>;
    /// Gives the file a new name (`stem` plus its own extension).
    fn rename(&mut self, stem: &str) -> Result<(), String>;
    /// What the title row says once saved.
    fn saved_text(&self) -> &'static str {
        Link::SAVED
    }
    /// Card 310: a file on a Starbase server (id, name, folder) for the folder icon; `None` for a
    /// file on this computer.
    fn server_place(&self) -> Option<(String, String, String)> {
        None
    }
    /// Card 310: one plain call to the connected server (the folder icon's place, list and move).
    fn server_call(&self, _method: &str, _path: &str) -> Option<starbase_design::ui::place_move::Answer> {
        None
    }
    /// Card 310: the server moved the file: its new folder, name and version, so the next save is a
    /// plain save of the same file (never a copy).
    fn moved(&mut self, _m: &starbase_design::ui::place_move::Moved) {}
}

/// A file's version on disk: its modification time and size.
type Version = (Option<SystemTime>, u64);

fn version_of(path: &Path) -> Option<Version> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len()))
}

/// A presentation file on this computer.
pub struct LocalFile {
    /// The folder a new presentation is made in.
    dir: PathBuf,
    /// The file; `None` until a new presentation's first save.
    path: Option<PathBuf>,
    /// The file's version when we last read or wrote it.
    seen: Option<Version>,
    /// A name claimed for a write that failed, whose empty file could not be removed either: the
    /// next try fills it instead of claiming another.
    claimed: Option<(PathBuf, Version)>,
}

impl LocalFile {
    /// An existing file.
    pub fn open(path: PathBuf) -> Self {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Self { dir, path: Some(path), seen: None, claimed: None }
    }

    /// A new presentation, made in `dir` on its first save.
    pub fn new_in(dir: PathBuf) -> Self {
        Self { dir, path: None, seen: None, claimed: None }
    }

    /// Makes a new file called `name` (made unique) with `bytes` in it. A failed write gives the name
    /// back, or keeps it for the next try; a file with anything in it is never touched.
    fn make(&mut self, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let path = match self.claimed.take() {
            Some((path, was)) if version_of(&path) == Some(was) => path,
            _ => claim(&self.dir, name).map_err(|e| format!("{}: {e}", self.dir.display()))?,
        };
        if let Err(e) = write_atomic(&path, bytes) {
            if let Some(left) = version_of(&path).filter(|(_, size)| *size == 0)
                && !give_back(&path)
            {
                self.claimed = Some((path.clone(), left));
            }
            return Err(format!("{}: {e}", path.display()));
        }
        Ok(path)
    }
}

impl Store for LocalFile {
    fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn location(&self) -> Option<PathBuf> {
        self.path.clone()
    }

    fn read(&mut self) -> Result<Vec<u8>, String> {
        let path = self.path.as_ref().ok_or("no file yet")?;
        let before = version_of(path);
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.seen = before;
        Ok(bytes)
    }

    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), WriteError> {
        let path = match &self.path {
            Some(p) => {
                // A file that is gone (moved or deleted elsewhere) is written again where it was.
                if let Some(now) = version_of(p)
                    && self.seen.is_some_and(|seen| seen != now)
                {
                    return Err(WriteError::ChangedElsewhere);
                }
                write_atomic(p, bytes).map_err(|e| WriteError::Other(format!("{}: {e}", p.display())))?;
                p.clone()
            }
            None => {
                std::fs::create_dir_all(&self.dir).map_err(|e| WriteError::Other(format!("{}: {e}", self.dir.display())))?;
                self.make(name, bytes).map_err(WriteError::Other)?
            }
        };
        self.seen = version_of(&path);
        self.path = Some(path);
        Ok(())
    }

    fn keep_copy(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.make(name, bytes)?;
        self.seen = version_of(&path);
        self.path = Some(path);
        Ok(())
    }

    fn rename(&mut self, stem: &str) -> Result<(), String> {
        let stem = stem.trim();
        if stem.is_empty() || stem.contains(['/', '\\']) || stem.starts_with('.') {
            return Err(format!("\"{stem}\" can't be a file name"));
        }
        let Some(old) = self.path.clone() else { return Err("the presentation isn't saved yet".into()) };
        let ext = old.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let new = old.with_file_name(format!("{stem}{ext}"));
        if new.exists() {
            return Err(format!("there is already a file called \"{stem}{ext}\""));
        }
        std::fs::rename(&old, &new).map_err(|e| e.to_string())?;
        self.path = Some(new);
        Ok(())
    }
}

/// Claims `dir/name`, or `dir/name (2)`, `(3)`… when a file of that name is already there, by making
/// it empty: two windows never get the same name. [`LocalFile::make`] then fills it.
fn claim(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let (stem, ext) = split(name);
    let mut path = dir.join(format!("{stem}{ext}"));
    let mut n = 2;
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
}

/// Removes a claimed file that could not be written. `false`: it is still there.
fn give_back(path: &Path) -> bool {
    #[cfg(test)]
    if tests::NO_REMOVING.get() {
        return false;
    }
    std::fs::remove_file(path).is_ok()
}

/// Writes `bytes` to a temporary file beside `path` and renames it over `path`, so a failed or
/// interrupted write leaves the previous file whole.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "presentation".into());
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let written = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    let done = written.and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

fn split(name: &str) -> (String, String) {
    match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), ".pptx".to_string()),
    }
}

/// Whether a saved file is the presentation itself (a PowerPoint package) rather than an export.
pub fn is_presentation(name: &str) -> bool {
    let lower = name.to_lowercase();
    SLIDE_EXTS.iter().any(|e| lower.ends_with(&format!(".{e}")))
}

/// The folders the desktop program uses.
#[derive(Clone, Debug)]
pub struct Folders {
    /// Where new presentations go: `~/Documents/Starbase`.
    pub documents: PathBuf,
    /// Our own data (the recent list): `$XDG_DATA_HOME/starbase`.
    pub data: PathBuf,
}

impl Folders {
    /// The user's folders (XDG on Linux), or `None` without a home folder.
    pub fn of_user() -> Option<Self> {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty()).map(PathBuf::from)?;
        let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map_or_else(|| home.join(".local/share"), PathBuf::from);
        let config = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map_or_else(|| home.join(".config"), PathBuf::from);
        // Windows and macOS say where Documents is (OneDrive's included); Linux: user-dirs.dirs.
        let docs = starbase_connect::system_documents_dir().or_else(|| documents_dir(&home, &config)).unwrap_or_else(|| home.join("Documents"));
        Some(Self { documents: docs.join("Starbase"), data: data.join("starbase") })
    }
}

/// The Documents folder from `~/.config/user-dirs.dirs` (`XDG_DOCUMENTS_DIR="$HOME/Documents"`).
fn documents_dir(home: &Path, config: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    let line = text.lines().find_map(|l| l.trim().strip_prefix("XDG_DOCUMENTS_DIR="))?;
    let value = line.trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    (path != home && path.is_absolute()).then_some(path)
}

/// The recent files, newest first, kept in `<data>/slides-recent.json`.
pub fn recent(folders: &Folders) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(folders.data.join("slides-recent.json")) else { return Vec::new() };
    serde_json::from_str::<Vec<PathBuf>>(&text).unwrap_or_default().into_iter().take(MAX_RECENT).collect()
}

fn remember(folders: &Folders, path: &Path) {
    let mut list = recent(folders);
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(MAX_RECENT);
    let written = std::fs::create_dir_all(&folders.data)
        .and_then(|()| serde_json::to_vec_pretty(&list).map_err(std::io::Error::other))
        .and_then(|json| write_atomic(&folders.data.join("slides-recent.json"), &json));
    if let Err(e) = written {
        log::warn!("recent files: {e}");
    }
}

/// What the window asks the program to do outside this window.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Open a file (here when this window holds nothing yet, else in a window of its own).
    Open(PathBuf),
    /// File › New presentation: a window of its own.
    New,
    /// File › Open: the system's Open dialog.
    Pick,
    /// File › Connect to a server… / Disconnect from <server>.
    Connect,
    Disconnect,
}

/// What a presentation holds: another one after every change (choosing a slide is none).
type Content = std::sync::Arc<deckcraft_engine::model::Presentation>;

struct State {
    store: Box<dyn Store>,
    folders: Folders,
    saved: Saved,
    news: Vec<String>,
    notice: Option<(String, f64)>,
    dirty_since: Option<f64>,
    retry: Option<(String, Vec<u8>, f64)>,
    /// A close was refused, because a save had failed ([`Link::refused`]).
    /// And what was said about it.
    refused: Option<(Content, String)>,
    /// Card 458: which of the engine's presentations is the file's.
    own: Own,
    /// DeckCraft's Save As was asked for ([`Link::save_copy`]).
    copy_next: bool,
    /// Save windows on their way.
    elsewhere: Elsewhere,
    /// DeckCraft was given a place for an export: it says in its own status line how that went.
    exporting: bool,
    /// An Open dialog on its way.
    picking: Option<Receiver<Option<PathBuf>>>,
    requests: Vec<Request>,
    /// The Starbase server this computer is connected to (its address), for the File menu.
    server: Option<String>,
}

/// The presentation's link to where it is kept.
#[derive(Clone)]
pub struct Link {
    state: Rc<RefCell<State>>,
    /// Milliseconds, for the quiet moment before saving (a fake clock in tests).
    clock: Rc<dyn Fn() -> f64>,
}

fn wall_clock() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// Whether the presentation has changes not handed to the store yet.
pub fn dirty(app: &SlideApp) -> bool {
    app.session.documents().iter().any(|d| d.is_dirty())
}

impl Link {
    /// What the title row says once saved.
    pub const SAVED: &str = "Saved to this computer";

    pub fn new(store: Box<dyn Store>, folders: Folders) -> Self {
        let state = State {
            store,
            folders,
            saved: Saved::Nothing,
            news: Vec::new(),
            notice: None,
            dirty_since: None,
            retry: None,
            refused: None,
            own: Own::default(),
            copy_next: false,
            elsewhere: Elsewhere::default(),
            exporting: false,
            picking: None,
            requests: Vec::new(),
            server: None,
        };
        Self { state: Rc::new(RefCell::new(state)), clock: Rc::new(wall_clock) }
    }

    /// The same link with another clock (tests).
    #[cfg(test)]
    pub fn with_clock(mut self, clock: impl Fn() -> f64 + 'static) -> Self {
        self.clock = Rc::new(clock);
        self
    }

    fn now(&self) -> f64 {
        (self.clock)()
    }

    /// Saves go to the store, always as .pptx; exports and File › Download ask where with the
    /// system's dialog.
    pub fn connect(&self, services: &mut Services) {
        let link = self.clone();
        services.download = Some(Box::new(move |name: &str, bytes: &[u8]| {
            if let Err(e) = link.save_elsewhere(name, bytes, false) {
                link.say(format!("Couldn't save \"{name}\": {e}"));
            }
        }));
        let link = self.clone();
        services.host_save = Some(Box::new(move |name: &str, bytes: &[u8], _save_as: bool| {
            if is_presentation(name) {
                // Card 458: another presentation is never saved into this file, whoever asks.
                if !link.state.borrow().own.may_save() {
                    return Err(NOT_THIS_WINDOW.into());
                }
                // Nor are bytes of another type.
                let file = link.name();
                if !file.is_empty() && !same_type(&file, name) {
                    return Err(ANOTHER_TYPE.into());
                }
                link.save(name, bytes.to_vec());
                return Ok(());
            }
            if name.to_lowercase().ends_with(".deckcraft") {
                return Err(
                    "Starbase keeps presentations as PowerPoint files (.pptx), so this one is saved as .pptx. Other formats: File › Download.".into(),
                );
            }
            link.save_elsewhere(name, bytes, false)
        }));
        // The engine's own Open would put the picked presentation in front of this one: Open is ours.
        if let Some(mut pick) = services.pick_open.take() {
            let link = self.clone();
            services.pick_open = Some(Box::new(move |purpose: &str| {
                if purpose == "open" {
                    link.home();
                    return None;
                }
                pick(purpose)
            }));
        }
        // So is its Save As, which writes a presentation itself, past this link, and goes on with
        // that file. Exports still ask where.
        if let Some(mut pick) = services.pick_save.take() {
            let link = self.clone();
            services.pick_save = Some(Box::new(move |name: &str| {
                if is_presentation(name) || name.to_lowercase().ends_with(".deckcraft") {
                    link.state.borrow_mut().copy_next = true;
                    return None;
                }
                let to = pick(name)?;
                let here = link.location();
                if let Err(why) = not_open(Path::new(&to), here.as_deref()) {
                    link.say(why);
                    return None;
                }
                link.state.borrow_mut().exporting = true;
                Some(to)
            }));
        }
    }

    /// The empty presentation in the window is not the file, and is never saved over it.
    pub fn stands_in(&self, app: &SlideApp) {
        if let Some(uid) = crate::own::shown(app) {
            self.state.borrow_mut().own.stand_in(uid);
        }
    }

    /// Makes the empty presentation in the window a new one: named, and the window's own.
    pub fn new_deck(&self, app: &mut SlideApp) {
        let blank = app.session.active().map(|d| d.doc.clone()).and_then(|doc| deckcraft_engine::cmd::file::save_bytes(&doc, "pptx").ok());
        if let Some(bytes) = blank {
            self.place(app, NEW_NAME, &bytes);
        }
    }

    /// Opens `bytes` in the window, which is then the file's own. False: they could not be opened, or
    /// only as a repaired copy without a name, which is not the file and is never saved over it.
    fn place(&self, app: &mut SlideApp, name: &str, bytes: &[u8]) -> bool {
        let mut own = self.state.borrow().own;
        let opened = crate::own::open(app, &mut own, name, bytes);
        self.state.borrow_mut().own = own;
        if opened && app.session.active().is_some_and(|d| d.path.as_deref() == Some(name)) {
            return true;
        }
        if opened {
            self.stands_in(app);
        }
        false
    }

    /// Card 458: the presentation in the window is the file's own, before anything is saved and
    /// after every frame.
    pub fn keep_own(&self, app: &mut SlideApp) {
        let mut own = self.state.borrow().own;
        let turn = crate::own::keep(app, &mut own);
        self.state.borrow_mut().own = own;
        match turn {
            Turn::Ours => {}
            Turn::Back(_) => self.say(ONE_IN_WINDOW.into()),
            Turn::Gone => self.open_again(app),
        }
    }

    /// The file's own presentation was closed: the file is read again, or what a failed save still
    /// holds is shown, which is newer.
    fn open_again(&self, app: &mut SlideApp) {
        // Any other presentation still open was never a file here.
        while !app.session.documents().is_empty() {
            app.session.close_document(0);
        }
        if let Err(e) = app.start_for_host() {
            log::error!("an empty presentation: {e}");
            return;
        }
        self.stands_in(app);
        let kept = self.state.borrow().retry.as_ref().map(|(name, bytes, _)| (name.clone(), bytes.clone()));
        let back = match kept {
            Some((name, bytes)) => self.show(app, &name, &bytes),
            // A new presentation, never saved.
            None if self.name().is_empty() => {
                self.new_deck(app);
                false
            }
            None => self.open(app),
        };
        if back {
            self.say(READ_AGAIN.into());
        }
    }

    /// Reads the file into the app (taking the place of the empty presentation it started
    /// with). `false`, and the reason in the title row, when it can't.
    pub fn open(&self, app: &mut SlideApp) -> bool {
        let read = self.state.borrow_mut().store.read();
        let name = self.name();
        match read {
            Ok(bytes) => self.show(app, &name, &bytes),
            Err(e) => {
                self.fail(&format!("Couldn't open the presentation: {e}"));
                false
            }
        }
    }

    /// Puts the file's `bytes` in the window; when they do not open, the title row says why.
    fn show(&self, app: &mut SlideApp, name: &str, bytes: &[u8]) -> bool {
        let opened = self.place(app, name, bytes);
        if opened {
            self.remember();
        } else {
            let why = app.status.as_ref().map(|(m, _)| m.clone()).unwrap_or_else(|| "not a presentation Starbase Slides can read".into());
            self.fail(&format!("Couldn't open \"{name}\": {why}"));
        }
        opened
    }

    /// Shows `msg` in the title row at once.
    pub fn say(&self, msg: String) {
        let t = self.now();
        self.state.borrow_mut().notice = Some((msg, t));
    }

    fn remember(&self) {
        let s = self.state.borrow();
        if let Some(p) = s.store.location() {
            remember(&s.folders, &p);
        }
    }

    /// The file's path, once it exists.
    pub fn location(&self) -> Option<PathBuf> {
        self.state.borrow().store.location()
    }

    /// Card 310: the folder icon follows the open file: a server file's place (with its calls
    /// sent through the connected server), or a computer file's folder.
    pub fn place_sync(&self, ctx: &egui::Context, app: &str) {
        use starbase_design::ui::place_move as pm;
        let place = self.state.borrow().store.server_place();
        match place {
            Some((id, name, folder)) => {
                pm::sync(app, "", Some((&id, &name, &folder)));
                pm::pump_with(ctx, &|m, p| self.state.borrow().store.server_call(m, p).unwrap_or_else(|| Err("not connected".into())));
            }
            None => match self.location() {
                Some(path) => pm::sync_local(Some(&path)),
                None => {
                    pm::sync_local(None);
                    pm::sync(app, "", None);
                }
            },
        }
        if let Some(m) = pm::take_moved() {
            self.state.borrow_mut().store.moved(&m);
        }
    }

    pub fn set_server(&self, url: Option<String>) {
        self.state.borrow_mut().server = url;
    }

    /// What the program should do next, taken.
    pub fn take_requests(&self) -> Vec<Request> {
        std::mem::take(&mut self.state.borrow_mut().requests)
    }

    /// Saves now, without waiting for the quiet moment (Ctrl+S, closing the window).
    pub fn save_now(&self, app: &mut SlideApp) {
        self.keep_own(app);
        self.state.borrow_mut().dirty_since = None;
        if let Err(e) = app.run("file.save", serde_json::json!({})) {
            app.set_status(e);
        }
    }

    /// Writes what a failed save still holds to its file. An empty presentation that stood there
    /// meanwhile ([`Self::stands_in`]) is then a new one, with what was made on it.
    pub fn save_kept(&self, app: &mut SlideApp) {
        self.keep_own(app);
        let Some((name, bytes, _)) = self.state.borrow_mut().retry.take() else { return };
        self.save(&name, bytes);
        let stood_in = {
            let s = self.state.borrow();
            s.retry.is_none() && s.own.is_empty()
        };
        if !stood_in {
            return;
        }
        let (file, changed) = (self.name(), dirty(app));
        self.new_deck(app);
        if self.state.borrow().own.is_empty() {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            s.store = Box::new(LocalFile::new_in(s.folders.documents.clone()));
        }
        if changed {
            self.save_now(app);
        }
        self.say(format!("Your last changes are saved in \"{file}\". This is a new presentation."));
    }

    /// DeckCraft's Save As: a copy where the person chooses. The window goes on with its own file.
    fn save_copy(&self, app: &SlideApp) {
        let Some(doc) = app.session.active().map(|d| d.doc.clone()) else { return };
        let name = self.name();
        // In the file's own type.
        let name = if is_presentation(&name) { name.as_str() } else { NEW_NAME };
        let asked = deckcraft_engine::cmd::file::save_bytes(&doc, &split(name).1.trim_start_matches('.').to_lowercase())
            .map_err(|e| e.to_string())
            .and_then(|bytes| self.save_elsewhere(&format!("Copy of {name}"), &bytes, true));
        if let Err(e) = asked {
            self.say(format!("Couldn't save a copy: {e}"));
        }
    }

    /// A copy, an export or File › Download: written where the person chooses.
    fn save_elsewhere(&self, name: &str, bytes: &[u8], copy: bool) -> Result<(), String> {
        let picked = ask_place(name, bytes)?;
        self.state.borrow_mut().elsewhere.ask(picked, bytes.to_vec(), copy);
        Ok(())
    }

    /// Writes what the Save windows have an answer for, and says how it went; also an export that
    /// DeckCraft could not write.
    fn settle_elsewhere(&self, app: &SlideApp, ctx: &egui::Context) {
        let (here, own) = (self.location(), self.name());
        let mut s = self.state.borrow_mut();
        let said = s.elsewhere.settle(Open { path: here.as_deref(), name: &own }, write_atomic);
        s.news.extend(said);
        if std::mem::take(&mut s.exporting)
            && let Some((status, _)) = app.status.as_ref().filter(|(m, _)| !m.starts_with("Exported "))
        {
            s.news.push(format!("Couldn't export: {status}"));
        }
        if !s.elsewhere.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    /// Whether closing was refused for this very failure, so that closing again quits: not when a save
    /// has worked since, nor when the document has changed since, nor once the sentence that says so
    /// has gone from the title row.
    pub fn refused(&self, app: &SlideApp) -> bool {
        let shown = crate::shell::Drive::notice(self);
        let s = self.state.borrow();
        s.refused
            .as_ref()
            .zip(app.session.active())
            .is_some_and(|((was, said), d)| std::sync::Arc::ptr_eq(was, &d.doc) && shown.as_ref() == Some(said))
    }

    /// Closing was refused, and `why` is said: the save of what is in the window failed.
    pub fn refuse(&self, app: &SlideApp, why: String) {
        self.state.borrow_mut().refused = app.session.active().map(|d| (d.doc.clone(), why.clone()));
        self.say(why);
    }

    /// Something isn't written yet: unsaved changes, or a save that failed.
    pub fn unsaved(&self, app: &SlideApp) -> bool {
        dirty(app) || self.state.borrow().retry.is_some()
    }

    /// Every frame: news for the status line, a picked file to open, and the save made by itself
    /// once the presentation has been left alone for a moment (never during a slideshow).
    pub fn tick(&self, app: &mut SlideApp, ctx: &egui::Context) {
        self.keep_own(app);
        if std::mem::take(&mut self.state.borrow_mut().copy_next) {
            self.save_copy(app);
        }
        self.settle_elsewhere(app, ctx);
        let news = std::mem::take(&mut self.state.borrow_mut().news);
        let t = self.now();
        for msg in news {
            let mut s = self.state.borrow_mut();
            if s.saved != Saved::Failed(msg.clone()) {
                s.notice = Some((msg.clone(), t));
            }
            drop(s);
            app.set_status(msg);
        }
        let picked = {
            let mut s = self.state.borrow_mut();
            match s.picking.as_ref().map(Receiver::try_recv) {
                Some(Ok(p)) => {
                    s.picking = None;
                    p
                }
                Some(Err(TryRecvError::Disconnected)) => {
                    s.picking = None;
                    None
                }
                Some(Err(TryRecvError::Empty)) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    None
                }
                None => None,
            }
        };
        if let Some(path) = picked {
            self.state.borrow_mut().requests.push(Request::Open(path));
        }
        let again = match &self.state.borrow().retry {
            Some((.., at)) if t - at >= RETRY_MS => true,
            Some(_) => {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
                false
            }
            None => false,
        };
        if again {
            self.save_kept(app);
        }
        let since = {
            let mut s = self.state.borrow_mut();
            if !dirty(app) || app.show.is_some() {
                s.dirty_since = None;
                return;
            }
            *s.dirty_since.get_or_insert(t)
        };
        if t - since >= QUIET_MS && !ctx.input(|i| i.pointer.any_down()) {
            self.save_now(app);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// The system's Open dialog, without freezing the window.
    pub fn pick(&self) {
        if self.state.borrow().picking.is_some() {
            return;
        }
        let start = self.state.borrow().folders.documents.clone();
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("open dialog".into()).spawn(move || {
            let _ = std::fs::create_dir_all(&start);
            let dialog = rfd::AsyncFileDialog::new().add_filter("Presentations", SLIDE_EXTS).set_directory(&start);
            let picked = pollster::block_on(dialog.pick_file()).map(|f| f.path().to_path_buf());
            let _ = tx.send(picked);
        });
        match spawned {
            Ok(_) => self.state.borrow_mut().picking = Some(rx),
            Err(e) => self.news(format!("Couldn't show the Open dialog: {e}")),
        }
    }

    fn news(&self, msg: String) {
        self.state.borrow_mut().news.push(msg);
    }

    fn fail(&self, msg: &str) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Failed(msg.to_string());
        s.news.push(msg.to_string());
    }

    /// One save: the file itself, a new file, or (changed elsewhere) a kept copy. A failed save
    /// is tried again after [`RETRY_MS`] unless a newer one comes.
    fn save(&self, name: &str, bytes: Vec<u8>) {
        let was_new = self.location().is_none();
        let r = {
            let mut s = self.state.borrow_mut();
            s.retry = None;
            s.store.write(name, &bytes)
        };
        let failed = match r {
            Ok(()) => None,
            Err(WriteError::ChangedElsewhere) => {
                let old = self.name();
                let (stem, ext) = split(&old);
                let copy = format!("{stem} (conflicted copy){ext}");
                let kept = self.state.borrow_mut().store.keep_copy(&copy, &bytes);
                match kept {
                    Ok(()) => {
                        let shown = self.name();
                        self.news(format!(
                            "\"{old}\" was changed elsewhere while you were editing. Yours is saved as \"{shown}\", open now. Nothing is lost."
                        ));
                        self.remember();
                        None
                    }
                    Err(e) => Some(format!("Not saved: the file changed elsewhere and a copy couldn't be made ({e})")),
                }
            }
            Err(WriteError::Other(e)) => Some(format!("Not saved: {e}")),
        };
        match failed {
            None => {
                {
                    let mut s = self.state.borrow_mut();
                    s.saved = Saved::Done;
                    s.refused = None;
                }
                if was_new {
                    self.remember();
                }
            }
            Some(why) => {
                self.fail(&format!("{why}. Trying again by itself."));
                let t = self.now();
                self.state.borrow_mut().retry = Some((name.to_string(), bytes, t));
            }
        }
    }
}

impl crate::shell::Drive for Link {
    fn follow_place(&self, ctx: &egui::Context) {
        self.place_sync(ctx, "slides");
    }
    fn name(&self) -> String {
        self.state.borrow().store.name()
    }

    fn saved(&self) -> Saved {
        self.state.borrow().saved.clone()
    }

    fn notice(&self) -> Option<String> {
        let s = self.state.borrow();
        let t = self.now();
        s.notice.as_ref().filter(|(_, at)| t - at < NOTICE_MS).map(|(m, _)| m.clone())
    }

    /// Never view-only here (a read-only file fails to save, and says so).
    fn view_only(&self) -> bool {
        false
    }

    /// File › Open and the logo: asks the program for its Open dialog ([`Link::pick`]).
    fn home(&self) {
        self.state.borrow_mut().requests.push(Request::Pick);
    }

    fn new_presentation(&self) {
        self.state.borrow_mut().requests.push(Request::New);
    }

    fn rename(&self, stem: &str) {
        let r = self.state.borrow_mut().store.rename(stem);
        match r {
            Ok(()) => self.remember(),
            Err(e) => self.news(format!("Couldn't rename: {e}")),
        }
    }

    fn saved_text(&self) -> String {
        self.state.borrow().store.saved_text().to_string()
    }

    fn desktop(&self) -> bool {
        true
    }

    fn recent(&self) -> Vec<PathBuf> {
        let s = self.state.borrow();
        let here = s.store.location();
        recent(&s.folders).into_iter().filter(|p| Some(p) != here.as_ref()).collect()
    }

    fn open_path(&self, path: PathBuf) {
        self.state.borrow_mut().requests.push(Request::Open(path));
    }

    fn server(&self) -> Option<String> {
        self.state.borrow().server.clone()
    }

    fn ask_connect(&self, connect: bool) {
        self.state.borrow_mut().requests.push(if connect { Request::Connect } else { Request::Disconnect });
    }
}

/// The system's Save window, on its own thread so the window keeps drawing. The answer is the place
/// chosen, `None` when cancelled. (`bytes` are for the tests, which see what is to be written.)
#[cfg_attr(not(test), allow(unused_variables, reason = "the tests look at the bytes"))]
fn ask_place(name: &str, bytes: &[u8]) -> Result<Receiver<Option<PathBuf>>, String> {
    let (tx, rx) = channel();
    #[cfg(test)]
    if ELSEWHERE.with_borrow_mut(|asked| asked.as_mut().map(|a| a.push((name.to_string(), bytes.to_vec()))).is_some()) {
        let _ = tx.send(PICKED.take());
        return Ok(rx);
    }
    let name = name.to_string();
    std::thread::Builder::new()
        .name("save dialog".into())
        .spawn(move || {
            let dialog = rfd::AsyncFileDialog::new().set_file_name(&name);
            let _ = tx.send(pollster::block_on(dialog.save_file()).map(|f| f.path().to_path_buf()));
        })
        .map_err(|e| format!("couldn't show the Save dialog: {e}"))?;
    Ok(rx)
}

#[cfg(test)]
thread_local! {
    /// In a test that sets it: the files [`ask_place`] asked a place for, instead of its dialog.
    pub static ELSEWHERE: RefCell<Option<Vec<(String, Vec<u8>)>>> = const { RefCell::new(None) };
    /// The place chosen in the next of those; `None`: cancelled.
    pub static PICKED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// A fresh folder for a test.
#[cfg(test)]
pub fn temp_dir(tag: &str) -> PathBuf {
    // Tests share one process and run in parallel: a tag used twice must still be two folders
    // (the second call wiped the first test's folder under it).
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("starslides-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
    use super::*;

    thread_local! {
        /// A folder where files can be made but not removed (some shares are like that).
        pub static NO_REMOVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A folder where writing "Notes.pptx" fails and its claimed file can't be removed, until the
    /// returned path (in the way of the temporary file) is gone.
    fn stuck(tag: &str) -> (PathBuf, PathBuf) {
        let dir = temp_dir(tag);
        let in_the_way = dir.join(format!(".Notes.pptx.{}.tmp", std::process::id()));
        std::fs::create_dir(&in_the_way).unwrap();
        NO_REMOVING.set(true);
        (dir, in_the_way)
    }

    fn all_files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_file())
            .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()))
            .collect();
        all.sort();
        all
    }

    #[test]
    fn desktop_a_name_that_could_not_be_written_is_used_again() {
        for copy in [false, true] {
            let (dir, in_the_way) = stuck(&format!("again-{copy}"));
            let mut f = LocalFile::new_in(dir.clone());
            let mut save = |bytes: &[u8]| if copy { f.keep_copy("Notes.pptx", bytes).is_ok() } else { f.write("Notes.pptx", bytes).is_ok() };
            for n in 0..3 {
                assert!(!save(b"mine"), "control: try {n} fails");
                assert_eq!(all_files(&dir), [("Notes.pptx".to_string(), Vec::new())], "try {n} left another empty file");
            }
            std::fs::remove_dir(&in_the_way).unwrap();
            assert!(save(b"mine"));
            assert_eq!(all_files(&dir), [("Notes.pptx".to_string(), b"mine".to_vec())]);
            NO_REMOVING.set(false);
        }
    }

    #[test]
    fn desktop_a_claimed_name_someone_else_filled_is_never_written_over() {
        let (dir, in_the_way) = stuck("filled");
        let mut f = LocalFile::new_in(dir.clone());
        assert!(f.write("Notes.pptx", b"mine").is_err(), "control: the write fails");
        std::fs::write(dir.join("Notes.pptx"), b"theirs").unwrap();
        std::fs::remove_dir(&in_the_way).unwrap();
        f.write("Notes.pptx", b"mine").unwrap();
        assert_eq!(std::fs::read(dir.join("Notes.pptx")).unwrap(), b"theirs");
        assert_eq!(std::fs::read(f.location().unwrap()).unwrap(), b"mine");
        assert_eq!(all_files(&dir).len(), 2);
        NO_REMOVING.set(false);
    }

    #[test]
    fn a_write_replaces_the_file_whole_and_leaves_no_temporary_file() {
        let dir = temp_dir("atomic");
        let path = dir.join("a.pptx");
        std::fs::write(&path, b"old").unwrap();
        let mut f = LocalFile::open(path.clone());
        f.read().unwrap();
        f.write("a.pptx", b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["a.pptx"]);
    }

    #[test]
    fn a_file_changed_elsewhere_is_never_overwritten() {
        let dir = temp_dir("changed");
        let path = dir.join("a.pptx");
        std::fs::write(&path, b"mine").unwrap();
        let mut f = LocalFile::open(path.clone());
        f.read().unwrap();
        std::fs::write(&path, b"someone else's, longer").unwrap();
        assert_eq!(f.write("a.pptx", b"mine, edited"), Err(WriteError::ChangedElsewhere));
        assert_eq!(std::fs::read(&path).unwrap(), b"someone else's, longer");
    }

    #[test]
    fn a_new_presentation_gets_a_name_of_its_own() {
        let dir = temp_dir("new");
        let mut f = LocalFile::new_in(dir.join("Starbase"));
        f.write(NEW_NAME, b"y").unwrap();
        let mut g = LocalFile::new_in(dir.join("Starbase"));
        g.write(NEW_NAME, b"z").unwrap();
        assert_eq!((f.name(), g.name()), (NEW_NAME.to_string(), "Untitled presentation (2).pptx".to_string()));
    }

    #[test]
    fn only_powerpoint_files_are_the_presentation() {
        assert!(is_presentation("a.PPTX") && is_presentation("t.potx") && !is_presentation("a.deckcraft") && !is_presentation("a.pdf"));
    }

    #[test]
    fn the_documents_folder_comes_from_user_dirs() {
        let home = temp_dir("home");
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::write(home.join(".config/user-dirs.dirs"), "XDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n").unwrap();
        assert_eq!(documents_dir(&home, &home.join(".config")), Some(home.join("Dokumente")));
    }
}

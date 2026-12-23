//! Local mode for the desktop program: the document is a file on this computer, kept the way the
//! browser's server link keeps a document on the Starbase server (server.rs), so the window
//! (shell.rs) talks to either through the same `Link` methods.
//!
//! - Open: `stardocs FILE`, File › Open (the system's file dialog), or the recent list.
//! - Save: by itself a couple of seconds after the last change, back to the same file, written
//!   to a temporary file beside it and renamed over it, so a crash never leaves half a file.
//! - Changed elsewhere (another program saved the file since we read or wrote it, spotted by its
//!   modification time and size): the file is never overwritten. This version is kept as a new
//!   file beside it, "<name> (conflicted copy)" (as in Starbase Sheets), and the window carries on with that
//!   copy, saying so: the same rule as the server's 409.
//! - A new document is made in `~/Documents/Starbase` on its first save, named after its first
//!   words as WordCraft suggests.
//! - Recent files are listed in the data folder (`$XDG_DATA_HOME/starbase`), never as hidden
//!   files beside the documents.
//!
//! Where the bytes go is a [`Store`]: [`LocalFile`], or a document on a Starbase server this
//! computer is connected to (serverfile.rs, `stardocs --server-file <id>`), behind the same
//! `Link`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::SystemTime;

use starbase_design::elsewhere::{Elsewhere, Open, put};
use starbase_design::own_doc::{ANOTHER_TYPE, NO_MERGE_HERE, NOT_THIS_WINDOW, Own, READ_AGAIN, Turn, same_type};
use starbase_templates::kinds;
use wordcraft_ui_egui::{FileDialogRequest, Services, WordApp};

use crate::opening::{self, Got};

/// How long the document must sit unchanged before it saves by itself (milliseconds).
const QUIET_MS: f64 = 2000.0;
/// How long after a failed save it is tried again (milliseconds).
const RETRY_MS: f64 = 15_000.0;
/// How long a message stays in the title row (milliseconds).
const NOTICE_MS: f64 = 20_000.0;
/// Most files kept in the recent list.
const MAX_RECENT: usize = 10;
/// The file types Open offers.
pub const DOC_EXTS: &[&str] = &["docx", "docm", "dotx", "dotm", "doc", "dot", "odt", "ott", "fodt", "rtf", "txt", "md", "html", "htm"];

/// What the title row says about saving (as `server::Saved`).
#[derive(Clone, Default, PartialEq, Debug)]
pub enum Saved {
    #[default]
    Nothing,
    #[allow(dead_code, reason = "local saves are made at once; the title row shows it for the server")]
    Saving,
    Done,
    /// Never on this computer (the browser's server link only, card 174); here so the shell matches one list.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "only the browser's server link goes offline"))]
    Offline,
    Failed(String),
}

/// Why a write didn't happen.
#[derive(Debug, PartialEq)]
pub enum WriteError {
    /// Someone else changed the file since we last read or wrote it: never overwrite it.
    ChangedElsewhere,
    Other(String),
}

/// Where a document's bytes live: a file on this computer ([`LocalFile`]), later a Starbase
/// server reached from the desktop. The `Link` does the rest (when to save, the copy rule).
pub trait Store {
    /// The file's name ("Report.docx"); empty before a new document's first save.
    fn name(&self) -> String;
    /// Where it is, for the recent list and the window title; `None` before the first save.
    fn location(&self) -> Option<PathBuf>;
    /// Reads the document and remembers its version.
    fn read(&mut self) -> Result<Vec<u8>, String>;
    /// Writes the document over the version last read or written. A new document is created
    /// under `name` (made unique) on its first write.
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), WriteError>;
    /// Writes `bytes` as a new file called `name` (made unique) beside this one, and carries on
    /// with that file.
    fn keep_copy(&mut self, name: &str, bytes: &[u8]) -> Result<(), String>;
    /// The first save of a file of a type that is only read ([`Link::only_read`]): `bytes` become a new
    /// Word file called `name` (made unique) beside it, and the store goes on with that one. The file
    /// itself is not touched. The answer is what to say about it.
    fn first_save(&mut self, name: &str, bytes: &[u8]) -> Result<String, String> {
        let original = self.name();
        self.keep_copy(name, bytes)?;
        Ok(kinds::saved_beside_note(&self.name(), &original))
    }
    /// Gives the file a new name (`stem` plus its own extension).
    fn rename(&mut self, stem: &str) -> Result<(), String>;
    /// File › Make a copy: copies the file as it is saved ("Copy of <name>", beside it).
    fn copy(&mut self) -> Result<Copied, String>;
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

/// Where File › Make a copy put the copy.
#[derive(Debug, PartialEq)]
pub enum Copied {
    /// A file on this computer.
    Local(PathBuf),
    /// A document on the Starbase server (its id and name).
    Server { id: String, name: String },
}

/// A file's version on disk: its modification time and size.
type Version = (Option<SystemTime>, u64);

fn version_of(path: &Path) -> Option<Version> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len()))
}

/// A document file on this computer.
pub struct LocalFile {
    /// The folder a new document is made in.
    dir: PathBuf,
    /// The file; `None` until a new document's first save.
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

    /// A new document, made in `dir` on its first save.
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
        let Some(old) = self.path.clone() else { return Err("the document isn't saved yet".into()) };
        let ext = old.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let new = old.with_file_name(format!("{stem}{ext}"));
        if new.exists() {
            return Err(format!("there is already a file called \"{stem}{ext}\""));
        }
        std::fs::rename(&old, &new).map_err(|e| e.to_string())?;
        self.path = Some(new);
        Ok(())
    }

    fn copy(&mut self) -> Result<Copied, String> {
        let src = self.path.clone().ok_or("the document isn't saved yet")?;
        let dest = claim(&self.dir, &format!("Copy of {}", self.name())).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        std::fs::copy(&src, &dest).map_err(|e| {
            let _ = std::fs::remove_file(&dest);
            format!("{}: {e}", dest.display())
        })?;
        Ok(Copied::Local(dest))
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
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "document".into());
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
        _ => (name.to_string(), ".docx".to_string()),
    }
}

/// Whether a file is saved in place (a Word or OpenDocument package). Any other type is only read, and
/// saving under such a name is an export.
fn is_document(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".docx", ".docm", ".dotx", ".dotm", ".odt"].iter().any(|e| lower.ends_with(e))
}

/// What the first save of a file that is only read is called: `original` with .docx for its ending.
fn word_name(original: &str) -> String {
    let stem = match original.rsplit_once('.') {
        Some((stem, end)) if DOC_EXTS.contains(&end.to_ascii_lowercase().as_str()) => stem,
        _ => original,
    };
    kinds::first_save_name(stem)
}

/// The folders local mode uses.
#[derive(Clone, Debug)]
pub struct Folders {
    /// Where new documents go: `~/Documents/Starbase`.
    pub documents: PathBuf,
    /// Our own data (the recent list): `$XDG_DATA_HOME/starbase`; Starbase's settings folder on
    /// Windows and macOS (`%APPDATA%\Starbase`, `~/Library/Application Support/Starbase`).
    pub data: PathBuf,
}

impl Folders {
    /// The user's folders (XDG on Linux, the system's on Windows and macOS), or `None` without a
    /// home folder.
    pub fn of_user() -> Option<Self> {
        // USERPROFILE: Windows has no HOME (as Starbase Sheets' localstore.rs does).
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty()).map(PathBuf::from)?;
        let data = match std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()) {
            Some(d) => PathBuf::from(d).join("starbase"),
            None if cfg!(any(windows, target_os = "macos")) => starbase_connect::config_dir().unwrap_or_else(|| home.join(".starbase")),
            None => home.join(".local/share/starbase"),
        };
        let config = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map_or_else(|| home.join(".config"), PathBuf::from);
        // Windows: the Documents Known Folder, which OneDrive can move; macOS: ~/Documents.
        let docs = starbase_connect::system_documents_dir().or_else(|| documents_dir(&home, &config)).unwrap_or_else(|| home.join("Documents"));
        Some(Self { documents: docs.join("Starbase"), data })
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
    // `$HOME/` alone means "no Documents folder": use the default.
    (path != home && path.is_absolute()).then_some(path)
}

/// The recent files, newest first, kept in `<data>/docs-recent.json`.
pub fn recent(folders: &Folders) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(folders.data.join("docs-recent.json")) else { return Vec::new() };
    serde_json::from_str::<Vec<PathBuf>>(&text).unwrap_or_default().into_iter().take(MAX_RECENT).collect()
}

fn remember(folders: &Folders, path: &Path) {
    let mut list = recent(folders);
    list.retain(|p| p != path);
    list.insert(0, path.to_path_buf());
    list.truncate(MAX_RECENT);
    let written = std::fs::create_dir_all(&folders.data)
        .and_then(|()| serde_json::to_vec_pretty(&list).map_err(std::io::Error::other))
        .and_then(|json| write_atomic(&folders.data.join("docs-recent.json"), &json));
    if let Err(e) = written {
        log::warn!("recent files: {e}");
    }
}

/// What the window asks the program to do outside this window: open another file (in a new
/// window when this one already holds a document), or start a new document.
#[derive(Debug, PartialEq)]
pub enum Request {
    Open(PathBuf),
    /// A document on the connected Starbase server (its id and name), in a window of its own.
    OpenServer(String, String),
    New,
    /// File › Open: the system's Open dialog.
    Pick,
    /// File › Connect to a server… / Disconnect from <server>.
    Connect,
    Disconnect,
}

struct State {
    store: Box<dyn Store>,
    folders: Folders,
    saved: Saved,
    news: Vec<String>,
    notice: Option<(String, f64)>,
    dirty_since: Option<f64>,
    retry: Option<(String, Vec<u8>, f64)>,
    download_next: bool,
    /// The file's password is asked for, over this document ([`opening::settled`]): until then the
    /// page is not the file, and nothing is saved.
    asking: Option<u64>,
    /// A close was refused, because a save had failed, and what was said ([`Link::refused`]).
    refused: Option<((u64, u64), String)>,
    /// The name typed in the title row for the first save of a file that is only read.
    first_name: Option<String>,
    /// A save in another type than the file's was refused: save it as what it is.
    save_again: bool,
    /// The engine's Save As was asked for, under this name ([`Link::save_copy`]).
    copy_next: Option<String>,
    /// Save windows on their way.
    elsewhere: Elsewhere,
    /// The document as the last [`Link::keep_own`] left it: with changes, and under which name.
    before: (bool, Option<PathBuf>),
    /// An export since then, which the engine takes for a save of the document.
    exported: bool,
    /// Card 458: which of the engine's documents is the file's.
    own: Own,
    /// An Open dialog on its way.
    picking: Option<Receiver<Option<PathBuf>>>,
    /// What the program should do next (see [`Request`]).
    requests: Vec<Request>,
    /// The Starbase server this computer is connected to (its address), for the File menu.
    server: Option<String>,
}

/// The document's link to where it is kept (local mode: a file on this computer).
#[derive(Clone)]
pub struct Link {
    state: Rc<RefCell<State>>,
    /// Milliseconds, for the quiet moment before saving (a fake clock in tests).
    clock: Rc<dyn Fn() -> f64>,
}

fn wall_clock() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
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
            download_next: false,
            asking: None,
            refused: None,
            first_name: None,
            save_again: false,
            copy_next: None,
            elsewhere: Elsewhere::default(),
            before: (false, None),
            exported: false,
            own: Own::default(),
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

    /// Saves go to the store; exports and File › Download ask where with the system's dialog.
    pub fn connect(&self, services: &mut Services) {
        services.async_saves = None;
        // WordCraft takes its host save path only while `download` is set: then `host_save` gets
        // every file, and exports come back here.
        let link = self.clone();
        services.download = Some(Box::new(move |name: &str, bytes: &[u8]| link.save_elsewhere(name, bytes, false)));
        // The engine's own Open would put the picked document in front of this one: Open is ours.
        // (A dialog whose answer never comes counts as cancelled.)
        if let Some(dialog) = services.file_dialog.take() {
            let link = self.clone();
            services.file_dialog = Some(Box::new(move |asked: FileDialogRequest| match &asked {
                FileDialogRequest::Open { purpose } if purpose == "document" => {
                    link.home();
                    channel().1
                }
                // Its Save As would go on with the picked file, past this link. Exports ask where.
                FileDialogRequest::Save { name, .. } if is_document(name) => {
                    link.state.borrow_mut().copy_next = Some(name.clone());
                    channel().1
                }
                _ => dialog(asked),
            }));
        }
        let link = self.clone();
        services.host_save = Some(Box::new(move |name: &str, bytes: &[u8], _save_as: bool| {
            // Asked for with this save, whatever becomes of it: never with a later one.
            let copy = std::mem::take(&mut link.state.borrow_mut().download_next);
            if !is_document(name) {
                link.state.borrow_mut().exported = true;
                return link.save_elsewhere(name, bytes, false);
            }
            if link.state.borrow().asking.is_some() {
                return Err("This document isn't open yet, so nothing is saved".into());
            }
            // Card 458: another document is never saved into this file, whoever asks.
            if !link.state.borrow().own.may_save() {
                return Err(NOT_THIS_WINDOW.into());
            }
            // Card 457: nor are bytes of another type (the engine's Save As makes Word files).
            if !link.fits(name) {
                link.state.borrow_mut().save_again = true;
                return Err(ANOTHER_TYPE.into());
            }
            if copy {
                let shown = link.name();
                link.save_elsewhere(if shown.is_empty() { name } else { &shown }, bytes, false)?;
            }
            link.save(name, bytes.to_vec());
            Ok(())
        }));
    }

    /// The window put document `id` there itself: it is the file's.
    pub fn owns(&self, id: u64) {
        self.state.borrow_mut().own.placed(id);
    }

    /// Card 458: the document in the window is the file's own, before anything is saved and after
    /// every frame. While a password is asked, [`Self::opened`] says whose the page is.
    pub fn keep_own(&self, app: &mut WordApp) {
        self.not_by_an_export(app);
        self.keep_page(app);
        self.state.borrow_mut().before = (app.session.dirty, app.session.path.clone());
    }

    /// An export is not a save of the document, though the engine counts some as one (.rtf): what
    /// wasn't saved still isn't, and the document keeps its name.
    fn not_by_an_export(&self, app: &mut WordApp) {
        let mut s = self.state.borrow_mut();
        if std::mem::take(&mut s.exported) {
            let (dirty, path) = s.before.clone();
            app.session.dirty |= dirty;
            app.session.path = path;
        }
    }

    fn keep_page(&self, app: &mut WordApp) {
        let (mut own, asking) = {
            let s = self.state.borrow();
            (s.own, s.asking.is_some())
        };
        // The engine is not run while `state` is borrowed: it calls back into this link.
        let turn = if asking { own.look(Some(app.session.document_id()), |id| app.session.is_open(id)) } else { opening::keep(app, &mut own) };
        self.state.borrow_mut().own = own;
        if asking {
            return;
        }
        match turn {
            Turn::Ours => {}
            Turn::Back(_) => self.say(NO_MERGE_HERE.into()),
            Turn::Gone => self.open_again(app),
        }
    }

    /// Whether the file is of a type that is only read (.doc, .rtf, .txt…): its first save makes a Word
    /// file beside it, as in the browser, and the window goes on with that.
    fn only_read(&self) -> bool {
        let file = self.file_name();
        !file.is_empty() && !is_document(&file)
    }

    /// The name of the file as it is on the disk or the server; empty before the first save.
    fn file_name(&self) -> String {
        self.state.borrow().store.name()
    }

    /// Whether bytes made for `name` are of the type of the file they would go into.
    fn fits(&self, name: &str) -> bool {
        self.file_name().is_empty() || same_type(&self.name(), name)
    }

    /// The engine writes the type its name for the document says: the name is the file's.
    fn name_page(&self, app: &mut WordApp) {
        let name = self.name();
        let now = app.session.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        if !name.is_empty() && !now.is_some_and(|now| same_type(&now, &name)) {
            app.session.path = Some(PathBuf::from(name));
        }
    }

    /// The file's own document was closed, and a blank page stands there: the file is read again, or
    /// what a failed save still holds is shown, which is newer.
    fn open_again(&self, app: &mut WordApp) {
        // Any other document still open was never a file here.
        let page = app.session.document_id();
        for other in app.session.documents().iter().map(|d| d.id).filter(|id| *id != page) {
            if let Err(e) = app.session.close_document(other) {
                log::warn!("another document stays open: {e}");
            }
        }
        let kept = self.state.borrow().retry.as_ref().map(|(name, bytes, _)| (name.clone(), bytes.clone()));
        let back = match kept {
            Some((name, bytes)) => {
                let got = opening::open(app, &name, &bytes);
                self.opened(app, &got)
            }
            // A new document, never saved: the blank page is it.
            None if self.name().is_empty() => false,
            None => self.open(app),
        };
        if back {
            self.say(READ_AGAIN.into());
        }
    }

    /// Reads the file into the app. `false` when it can't: the reason is in the title row, and the
    /// blank page is a new document ([`Self::not_opened`]). `true` also while its password is asked
    /// for: [`Self::tick`] sees what comes of that.
    pub fn open(&self, app: &mut WordApp) -> bool {
        let read = self.state.borrow_mut().store.read();
        let name = self.file_name();
        match read {
            Ok(bytes) => {
                let got = opening::open(app, &name, &bytes);
                self.opened(app, &got)
            }
            Err(e) => {
                self.not_opened(app, &format!("Couldn't open the document: {e}"));
                false
            }
        }
    }

    /// What became of opening the file. `false`: it is not on the page, and won't be.
    fn opened(&self, app: &mut WordApp, got: &Got) -> bool {
        self.state.borrow_mut().asking = None;
        // The keyboard is the page's again, after a password question too.
        app.canvas.want_focus = !matches!(got, Got::Asking(_));
        match got {
            Got::Shown => {
                self.owns(app.session.document_id());
                self.name_page(app);
                self.remember();
            }
            Got::Asking(over) => self.state.borrow_mut().asking = Some(*over),
            Got::Failed(why) => {
                self.not_opened(app, &format!("Couldn't open \"{}\" ({why})", self.file_name()));
                return false;
            }
        }
        true
    }

    /// The file is not on the page: what is typed there is a new document, and the file is never
    /// written (card 418: the blank page was saved over it). Only while a failed save is still to be
    /// written to the file does the link stay with it; then the blank page is nobody's.
    fn not_opened(&self, app: &WordApp, why: &str) {
        let t = self.now();
        let mut s = self.state.borrow_mut();
        log::warn!("{why}");
        let page = app.session.document_id();
        if s.retry.is_some() {
            s.own.stand_in(page);
            s.notice = Some((format!("{why}. Your last changes are still being saved to it. This empty page isn't saved."), t));
            return;
        }
        s.own.placed(page);
        s.store = Box::new(LocalFile::new_in(s.folders.documents.clone()));
        s.notice = Some((format!("{why}. This is a new document."), t));
    }

    fn remember(&self) {
        let s = self.state.borrow();
        if let Some(p) = s.store.location() {
            remember(&s.folders, &p);
        }
    }

    /// No shared drive in local mode, so no reason to give.
    pub fn view_reason(&self) -> Option<String> {
        None
    }

    /// Never view-only in local mode (a read-only file fails to save, and says so).
    pub fn view_only(&self) -> bool {
        false
    }

    /// Never comment-only either: a commenter's saves to a server document are refused by the
    /// server, and say so.
    pub fn comment_only(&self) -> bool {
        false
    }

    /// File › Make a copy: saves what isn't saved yet, then copies the file ("Copy of <name>",
    /// beside it; on the server, beside it or in your own folder) and opens the copy in a window
    /// of its own.
    pub fn make_copy(&self, app: &mut WordApp) {
        let new = || self.state.borrow().store.name().is_empty();
        if self.unsaved(app) || new() {
            self.save_now(app);
        }
        if self.unsaved(app) || new() {
            self.news("Couldn't make a copy: the document isn't saved yet".into());
            return;
        }
        let r = self.state.borrow_mut().store.copy();
        match r {
            Ok(Copied::Local(path)) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.news(format!("Made \"{name}\""));
                self.open_path(path);
            }
            Ok(Copied::Server { id, name }) => {
                self.news(format!("Made \"{name}\""));
                self.state.borrow_mut().requests.push(Request::OpenServer(id, name));
            }
            Err(e) => self.news(format!("Couldn't make a copy: {e}")),
        }
    }

    /// Local documents have no one to share with yet: that comes with a server.
    pub fn can_share(&self) -> bool {
        false
    }

    /// Version history is kept by a Starbase server; a local file has none (the panel says so,
    /// and the calls below are never made).
    pub fn has_history(&self) -> bool {
        false
    }
    pub fn load_history(&self, _before: Option<String>) {}
    pub fn take_history(&self) -> Option<(Result<crate::versions::Listing, String>, bool)> {
        None
    }
    pub fn previewing(&self) -> bool {
        false
    }
    #[cfg_attr(not(test), allow(dead_code, reason = "the test state only"))]
    pub fn page_word(&self) -> &'static str {
        "live"
    }
    pub fn show_version(&self, _v: &str) {}
    pub fn end_preview(&self) {}
    pub fn restore_version(&self, _v: &str) {}
    pub fn copy_version(&self, _v: &str) {}
    pub fn name_version(&self, _v: &str, _name: &str) {}

    /// File › Open and the logo: asks the program for its Open dialog ([`Link::pick`]).
    pub fn home(&self) {
        self.state.borrow_mut().requests.push(Request::Pick);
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
            let dialog = rfd::AsyncFileDialog::new().add_filter("Documents", DOC_EXTS).set_directory(&start);
            let picked = pollster::block_on(dialog.pick_file()).map(|f| f.path().to_path_buf());
            let _ = tx.send(picked);
        });
        match spawned {
            Ok(_) => self.state.borrow_mut().picking = Some(rx),
            Err(e) => self.news(format!("Couldn't show the Open dialog: {e}")),
        }
    }

    /// File › New document: a new window.
    /// The browser's New popup place; the desktop program keeps its own New (card 293 AR #11).
    #[allow(clippy::unused_self, reason = "the same call as the browser's Link")]
    pub fn new_place(&self) -> Option<(String, String)> {
        None
    }

    pub fn new_document(&self) {
        self.state.borrow_mut().requests.push(Request::New);
    }

    /// Opens `path` (File › Open recent, a dropped file).
    pub fn open_path(&self, path: PathBuf) {
        self.state.borrow_mut().requests.push(Request::Open(path));
    }

    /// File › Connect to a server… (`true`) or Disconnect (`false`).
    pub fn ask_connect(&self, connect: bool) {
        self.state.borrow_mut().requests.push(if connect { Request::Connect } else { Request::Disconnect });
    }

    /// The server this computer is connected to (its address), as the File menu shows it.
    pub fn server(&self) -> Option<String> {
        self.state.borrow().server.clone()
    }

    pub fn set_server(&self, url: Option<String>) {
        self.state.borrow_mut().server = url;
    }

    /// What the title row says once saved ("Saved to this computer", or to the server).
    pub fn saved_text(&self) -> String {
        self.state.borrow().store.saved_text().to_string()
    }

    /// What the program should do next, taken.
    pub fn take_requests(&self) -> Vec<Request> {
        std::mem::take(&mut self.state.borrow_mut().requests)
    }

    /// The recent files (File › Open recent), newest first, without this one.
    pub fn recent(&self) -> Vec<PathBuf> {
        let s = self.state.borrow();
        let here = s.store.location();
        recent(&s.folders).into_iter().filter(|p| Some(p) != here.as_ref()).collect()
    }

    /// The file's path as text once it exists.
    pub fn id(&self) -> Option<String> {
        self.state.borrow().store.location().map(|p| p.to_string_lossy().into_owned())
    }

    /// Where the file is, once it exists.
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

    /// The browser's server link only (a `.doc`/`.rtf` before its first save, card 340 S2d).
    #[allow(clippy::unused_self, reason = "the same call as the browser's Link")]
    pub fn first_pick_open(&self) -> bool {
        false
    }

    /// See [`Self::first_pick_open`].
    #[allow(clippy::unused_self, reason = "the same call as the browser's Link")]
    pub fn take_first_pick(&self) {}

    /// The name in the title row: the file's, or that of the Word file its first save makes.
    pub fn name(&self) -> String {
        if !self.only_read() {
            return self.file_name();
        }
        let s = self.state.borrow();
        s.first_name.clone().unwrap_or_else(|| word_name(&s.store.name()))
    }

    /// A local file is never offline (the browser's server link only, card 174).
    pub fn offline(&self) -> bool {
        false
    }

    /// No unsent-changes store for a local file (the browser's server link only, card 174).
    pub fn unsent_words(&self) -> Option<String> {
        None
    }

    pub fn notice(&self) -> Option<String> {
        let s = self.state.borrow();
        let t = self.now();
        s.notice.as_ref().filter(|(_, at)| t - at < NOTICE_MS).map(|(m, _)| m.clone())
    }

    pub fn saved(&self) -> Saved {
        self.state.borrow().saved.clone()
    }

    /// File › Download › Word: save, and save a copy where the person chooses.
    pub fn download_next(&self) {
        self.state.borrow_mut().download_next = true;
    }

    /// File › Move to bin: local files have no Bin (only a Starbase server keeps one).
    pub fn move_to_bin(&self) {
        self.news("Move to bin needs a Starbase server".into());
    }

    pub fn rename(&self, stem: &str) {
        // Not the file that is only read: the name is for the one its first save makes.
        if self.only_read() {
            let name = kinds::first_save_name(stem);
            if name.starts_with('.') || name.contains(['/', '\\']) {
                self.news(format!("Couldn't rename: \"{stem}\" can't be a file name"));
                return;
            }
            self.news(format!("Its first save will be called \"{name}\"; the original keeps its name"));
            self.state.borrow_mut().first_name = Some(name);
            return;
        }
        let r = self.state.borrow_mut().store.rename(stem);
        match r {
            Ok(()) => self.remember(),
            Err(e) => self.news(format!("Couldn't rename: {e}")),
        }
    }

    /// Saves now, without waiting for the quiet moment (closing the window).
    pub fn save_now(&self, app: &mut WordApp) {
        self.keep_own(app);
        self.name_page(app);
        {
            let mut s = self.state.borrow_mut();
            s.dirty_since = None;
            s.save_again = false;
        }
        crate::shell::run(app, "file.save", serde_json::json!({}));
    }

    /// Writes what a failed save still holds to its file. An empty page that stood there meanwhile
    /// ([`Self::not_opened`]) is then a new document, with what was typed on it.
    pub fn save_kept(&self, app: &mut WordApp) {
        self.keep_own(app);
        let Some((name, bytes, _)) = self.state.borrow_mut().retry.take() else { return };
        self.save(&name, bytes);
        let t = self.now();
        let mut s = self.state.borrow_mut();
        if s.retry.is_some() || !s.own.is_empty() {
            return;
        }
        let file = s.store.name();
        s.own.placed(app.session.document_id());
        s.store = Box::new(LocalFile::new_in(s.folders.documents.clone()));
        s.notice = Some((format!("Your last changes are saved in \"{file}\". This page is a new document."), t));
    }

    /// Whether closing was refused for this very failure, so that closing again quits: not when a save
    /// has worked since, nor when the document has changed since, nor once the sentence that says so
    /// has gone from the title row.
    pub fn refused(&self, app: &WordApp) -> bool {
        let shown = self.notice();
        let s = self.state.borrow();
        s.refused.as_ref().is_some_and(|(was, said)| *was == (app.session.document_id(), app.session.rev()) && shown.as_ref() == Some(said))
    }

    /// Closing was refused, and `why` is said: the save of what is in the window failed.
    pub fn refuse(&self, app: &WordApp, why: String) {
        self.state.borrow_mut().refused = Some(((app.session.document_id(), app.session.rev()), why.clone()));
        self.say(why);
    }

    /// The engine's Save As, under its `name`: a copy where the person chooses. The window goes on with
    /// its own file.
    fn save_copy(&self, app: &WordApp, name: &str) {
        let own = self.name();
        // In the file's own type; a Word template asked for as such stays one.
        let name = if own.is_empty() || name.to_lowercase().ends_with(".dotx") { name } else { &own };
        let password = app.session.password.as_ref().map(wordcraft_engine::Password::as_str);
        let opts = wordcraft_engine::cmd::file::export_options(&app.session, &serde_json::json!({}));
        let asked = wordcraft_engine::io::save_bytes_with(name, &app.session.doc, password, &opts)
            .and_then(|bytes| self.save_elsewhere(&format!("Copy of {name}"), &bytes, true));
        if let Err(e) = asked {
            self.say(format!("Couldn't save a copy: {e}"));
        }
    }

    /// A copy, an export or File › Download: written where the person chooses. A place the engine has
    /// asked for already (its exports) is not asked for again.
    fn save_elsewhere(&self, name: &str, bytes: &[u8], copy: bool) -> Result<(), String> {
        if Path::new(name).is_absolute() {
            let (here, own) = (self.location(), self.file_name());
            let r = put(Path::new(name), bytes, copy, Open { path: here.as_deref(), name: &own }, write_atomic);
            return r.map(|_| ()).inspect_err(|why| self.say(why.clone()));
        }
        let picked = ask_place(name, bytes)?;
        self.state.borrow_mut().elsewhere.ask(picked, bytes.to_vec(), copy);
        Ok(())
    }

    /// Writes what the Save windows have an answer for, and says how it went.
    fn settle_elsewhere(&self, ctx: &egui::Context) {
        let (here, own) = (self.location(), self.file_name());
        let mut s = self.state.borrow_mut();
        let said = s.elsewhere.settle(Open { path: here.as_deref(), name: &own }, write_atomic);
        s.news.extend(said);
        if !s.elsewhere.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    /// Something isn't written yet: unsaved changes, or a save that failed.
    pub fn unsaved(&self, app: &WordApp) -> bool {
        app.session.dirty || self.state.borrow().retry.is_some()
    }

    /// Every frame: news for the status line, a picked file to open, and the save made by itself
    /// once the document has been left alone for a moment.
    pub fn tick(&self, app: &mut WordApp, ctx: &egui::Context) {
        self.keep_own(app);
        let copy = self.state.borrow_mut().copy_next.take();
        if let Some(name) = copy {
            self.save_copy(app, &name);
        }
        self.settle_elsewhere(ctx);
        if self.state.borrow().save_again {
            self.save_now(app);
            // Once: a save that still has another type is a failed one.
            if std::mem::take(&mut self.state.borrow_mut().save_again) {
                self.fail(&format!("Not saved: {ANOTHER_TYPE}"));
            }
        }
        // Card 366: a pasted table cut to 63 columns says so in the title row, like other news.
        if let Some(note) = crate::shell::take_paste_note(app) {
            self.news(note);
        }
        let news = std::mem::take(&mut self.state.borrow_mut().news);
        let t = self.now();
        for msg in news {
            let mut s = self.state.borrow_mut();
            if s.saved != Saved::Failed(msg.clone()) {
                s.notice = Some((msg.clone(), t));
            }
            drop(s);
            app.status(msg);
        }
        let asked = self.state.borrow().asking;
        if let Some(over) = asked {
            let Some(got) = opening::settled(app, over) else { return };
            self.opened(app, &got);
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
            self.open_path(path);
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
            if !app.session.dirty {
                s.dirty_since = None;
                return;
            }
            *s.dirty_since.get_or_insert(t)
        };
        if t - since >= QUIET_MS && !ctx.input(|i| i.pointer.any_down()) {
            self.save_now(app);
            // What it has to say (a Word file made) is shown now, not at the next touch.
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Shows `msg` in the title row at once (WordCraft's own status line is hidden in Docs).
    pub fn say(&self, msg: String) {
        let t = self.now();
        self.state.borrow_mut().notice = Some((msg, t));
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
        let first = self.only_read().then(|| self.name());
        let r = {
            let mut s = self.state.borrow_mut();
            s.retry = None;
            match &first {
                // Never into the file itself, which is of another type (card 457).
                Some(word) => s.store.first_save(word, &bytes).map(|note| s.news.push(note)).map_err(WriteError::Other),
                None => s.store.write(name, &bytes),
            }
        };
        let failed = match r {
            Ok(()) => None,
            Err(WriteError::ChangedElsewhere) => {
                let old = self.file_name();
                let (stem, ext) = split(&old);
                // The same name Starbase Sheets uses; keep_copy makes it free.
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
                    s.first_name = None;
                }
                if was_new || first.is_some() {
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
    let dir = std::env::temp_dir().join(format!("stardocs-{tag}-{}", std::process::id()));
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

    /// A folder where writing "Notes.docx" fails and its claimed file can't be removed, until the
    /// returned path (in the way of the temporary file) is gone.
    fn stuck(tag: &str) -> (PathBuf, PathBuf) {
        let dir = temp_dir(tag);
        let in_the_way = dir.join(format!(".Notes.docx.{}.tmp", std::process::id()));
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
            let mut save = |bytes: &[u8]| if copy { f.keep_copy("Notes.docx", bytes).is_ok() } else { f.write("Notes.docx", bytes).is_ok() };
            for n in 0..3 {
                assert!(!save(b"mine"), "control: try {n} fails");
                assert_eq!(all_files(&dir), [("Notes.docx".to_string(), Vec::new())], "try {n} left another empty file");
            }
            std::fs::remove_dir(&in_the_way).unwrap();
            assert!(save(b"mine"));
            assert_eq!(all_files(&dir), [("Notes.docx".to_string(), b"mine".to_vec())]);
            NO_REMOVING.set(false);
        }
    }

    #[test]
    fn desktop_a_claimed_name_someone_else_filled_is_never_written_over() {
        let (dir, in_the_way) = stuck("filled");
        let mut f = LocalFile::new_in(dir.clone());
        assert!(f.write("Notes.docx", b"mine").is_err(), "control: the write fails");
        std::fs::write(dir.join("Notes.docx"), b"theirs").unwrap();
        std::fs::remove_dir(&in_the_way).unwrap();
        f.write("Notes.docx", b"mine").unwrap();
        assert_eq!(std::fs::read(dir.join("Notes.docx")).unwrap(), b"theirs");
        assert_eq!(std::fs::read(f.location().unwrap()).unwrap(), b"mine");
        assert_eq!(all_files(&dir).len(), 2);
        NO_REMOVING.set(false);
    }

    #[test]
    fn a_write_replaces_the_file_whole_and_leaves_no_temporary_file() {
        let dir = temp_dir("atomic");
        let path = dir.join("a.docx");
        std::fs::write(&path, b"old").unwrap();
        let mut f = LocalFile::open(path.clone());
        f.read().unwrap();
        f.write("a.docx", b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["a.docx"]);
    }

    #[test]
    fn a_file_changed_elsewhere_is_never_overwritten() {
        let dir = temp_dir("changed");
        let path = dir.join("a.docx");
        std::fs::write(&path, b"mine").unwrap();
        let mut f = LocalFile::open(path.clone());
        f.read().unwrap();
        std::fs::write(&path, b"someone else's, longer").unwrap();
        assert_eq!(f.write("a.docx", b"mine, edited"), Err(WriteError::ChangedElsewhere));
        assert_eq!(std::fs::read(&path).unwrap(), b"someone else's, longer");
    }

    #[test]
    fn a_new_document_gets_a_name_of_its_own() {
        let dir = temp_dir("new");
        std::fs::write(dir.join("Notes.docx"), b"x").unwrap();
        let mut f = LocalFile::new_in(dir.join("Starbase"));
        f.write("Notes.docx", b"y").unwrap();
        let mut g = LocalFile::new_in(dir.join("Starbase"));
        g.write("Notes.docx", b"z").unwrap();
        assert_eq!((f.name(), g.name()), ("Notes.docx".to_string(), "Notes (2).docx".to_string()));
    }

    #[test]
    fn the_documents_folder_comes_from_user_dirs() {
        let home = temp_dir("home");
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::write(home.join(".config/user-dirs.dirs"), "XDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n").unwrap();
        assert_eq!(documents_dir(&home, &home.join(".config")), Some(home.join("Dokumente")));
    }
}

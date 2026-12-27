//! Where the Drive home screen's files live: the seam between the home screen (home/) and the
//! place that keeps the files.
//!
//! The home screen speaks the server's files API (`api/files…`, `api/folders…`, `api/bin…`,
//! crates/server) through a [`Store`]. In the browser that is the server itself ([`ServerStore`],
//! `fetch` on the same site). In the desktop app's local mode it is [`crate::localstore`], which
//! answers the same calls from a folder on disk (`~/Documents/Starbase`). A later "connect to a
//! server" desktop job plugs a native HTTP client in here.
//!
//! What can't be a files-API call (opening a file, starting a new one, picking files to upload,
//! saving a download, small per-person settings) is a method of its own.

use std::rc::Rc;

use gridcraft_engine::model::Workbook;

/// An HTTP method of the files API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
    /// The web app's spreadsheet saves (files.rs) and photo edits (home/photo_edit.rs).
    Put,
    Delete,
}

/// What a Paste found on the computer's clipboard: how it went ("ok", "none", "mine": Starbase's
/// own Copy is there, "denied", "insecure": plain http) and the pictures (name, bytes).
#[derive(Debug, Default)]
pub(crate) struct Pasted {
    pub status: String,
    pub files: Vec<(String, Vec<u8>)>,
}

/// The answer to one call: the status and the body, or why there was none.
pub(crate) type Answer = Result<(u16, Vec<u8>), String>;
/// What to do with the answer; it runs on the UI thread, during [`Store::poll`] or straight away.
pub(crate) type Done = Box<dyn FnOnce(Answer)>;
/// The bytes of a picked or dropped file; `None` when the browser could not read it. Such a file is
/// handed on all the same, so that the person is told its name (card 675).
pub(crate) type FileRead = Option<Vec<u8>>;
/// Gets a file's bytes, once they are read.
pub(crate) type GotRead = Box<dyn FnOnce(FileRead)>;
/// Gets the files picked in one go, before any of them is read.
pub(crate) type GotFile = Box<dyn Fn(Vec<PickedFile>)>;

/// A file the person picked or dropped. What it is, is known at once; its bytes come when they are
/// asked for ([`PickedFile::read`]), which can take long or never answer (card 675). Its date travels
/// with it, never through a shared list (card 193 S4 data review 3).
pub(crate) struct PickedFile {
    /// Its name, or its path from the folder picked (`Pics/2024/a.jpg`).
    pub name: String,
    pub size: u64,
    /// Last-modified time (ms since 1970; 0 = unknown).
    pub modified: u64,
    read: Box<dyn FnOnce(GotRead)>,
}

impl PickedFile {
    pub fn new(name: String, size: u64, modified: u64, read: Box<dyn FnOnce(GotRead)>) -> Self {
        Self { name, size, modified, read }
    }
    /// A file whose bytes are here already (`None`: it could not be read).
    #[cfg_attr(all(target_arch = "wasm32", not(test)), allow(dead_code))]
    pub fn here(name: String, bytes: FileRead, modified: u64) -> Self {
        let size = bytes.as_ref().map_or(0, |b| b.len() as u64);
        Self::new(name, size, modified, Box::new(move |got| got(bytes)))
    }
    /// Reads it; `got` is called with the bytes, now or later.
    pub fn read(self, got: GotRead) {
        (self.read)(got);
    }
}

/// `?a=1&new=doc&dir=X` without `key`: `?a=1&dir=X` ("" when nothing is left).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn without_param(search: &str, key: &str) -> String {
    let kept: Vec<&str> = search.trim_start_matches('?').split('&').filter(|p| !p.is_empty() && p.split('=').next() != Some(key)).collect();
    if kept.is_empty() { String::new() } else { format!("?{}", kept.join("&")) }
}

/// The value of `key` in a `?a=1&b=2` address string ("" counts as absent). The web store and the
/// tests read the address through this one function.
pub(crate) fn param(search: &str, key: &str) -> Option<String> {
    search
        .trim_start_matches('?')
        .split('&')
        .filter_map(|p| p.split_once('=').or(Some((p, ""))))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.replace('+', " "))
        .map(|v| urlencoding_decode(&v))
        .filter(|v| !v.is_empty())
}

fn urlencoding_decode(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(x) = v.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(x);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) trait Store {
    /// One call to the files API, `url` relative to the app (`api/files?…`).
    fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done);
    /// The same with an `If-Match` header (photo edits); stores without one ignore it.
    fn call_if(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, if_match: Option<String>, done: Done) {
        let _ = if_match;
        self.call(ctx, method, url, body, done);
    }
    /// Runs the `done` of calls answered since last time (each frame, before anything else).
    fn poll(&self) {}
    /// Opens a listed file: a spreadsheet in Starbase Sheets, a document in Starbase Docs.
    fn open(&self, id: &str, name: &str) -> Result<(), String>;
    /// Opens a file just made with the New popup from Drive or an app home (card 293 Q5): on the
    /// web in this same tab, so Back returns to Drive; elsewhere as [`Store::open`].
    fn open_here(&self, id: &str, name: &str) -> Result<(), String> {
        self.open(id, name)
    }
    /// Starts a new spreadsheet, or a new document, saved in `folder`.
    #[allow(dead_code)] // card 293 S5: Drive uses the New popup now; the editors still use it until S8
    fn new_file(&self, folder: &str, document: bool) -> Result<(), String>;
    /// Asks which files to upload; `got` gets all those picked at once.
    fn pick_files(&self, got: GotFile);
    /// Asks for one file (a new version of a file); a drop on the chooser can still hand over more.
    fn pick_one(&self, got: GotFile) {
        self.pick_files(got);
    }
    /// Asks for a folder to upload; `got` gets all its files at once, named by path from the folder
    /// picked (`Pics/2024/a.jpg`). Only the web app offers it.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn pick_folder(&self, _got: GotFile) {}
    /// Asks for pictures and videos (a phone offers its camera roll and camera); default: any file.
    fn pick_media(&self, got: GotFile) {
        self.pick_files(got);
    }
    /// Pictures on the computer's clipboard (`from_key`: the Ctrl+V paste event's). `got` is called
    /// once with what came (status "ok", "none", "mine", "denied" or "insecure"; see index.html).
    fn paste_pictures(&self, _from_key: bool, got: Box<dyn FnOnce(Pasted)>) {
        got(Pasted { status: "none".into(), files: Vec::new() });
    }
    /// Starbase's own Copy or Cut happened: put `text` on the computer's clipboard to stand for it. `refused`:
    /// what the message bar says when the clipboard does not take it, if anything.
    fn clip_mark(&self, _ctx: &egui::Context, _text: &str, _refused: Option<starbase_design::copy_out::Taken>) {}
    /// While on, Ctrl+V on the app's canvas briefly moves the page focus to a hidden editable box,
    /// so the browser fires its paste event (with the pictures) in Firefox too.
    fn paste_catch(&self, _on: bool) {}
    /// Whether a menu's Paste may read pictures from the computer's clipboard (https pages).
    fn can_read_clipboard(&self) -> bool {
        false
    }
    /// Hands a downloaded file to the person (the browser's download, or a Save dialog).
    fn download(&self, name: &str, bytes: &[u8]) -> Result<(), String>;
    /// A small per-person setting (grid or list, sort order); missing means the default.
    fn setting(&self, key: &str) -> Option<String>;
    fn set_setting(&self, key: &str, value: &str);
    /// The folder to show first, if one was asked for (`?dir=` on the web).
    fn start_dir(&self) -> Option<String> {
        None
    }
    /// The app page to show first (`?app=<slug>` on the web: an editor's app switcher, card #51).
    fn start_app(&self) -> Option<String> {
        None
    }
    /// The file that Sheets or Docs moved to the bin just before this page opened; given once.
    fn take_binned(&self) -> Option<starbase_design::drive::Binned> {
        None
    }
    /// The New popup to open at once (`?new=<doc|sheet|slides>` on the web, card 293), taken
    /// from the address so Back or a reload never opens it again.
    fn start_new(&self) -> Option<String> {
        None
    }
    /// Whether presentations can be made here ("New presentation"): in the browser, and on the
    /// desktop with Starbase Slides beside the Drive.
    fn has_slides(&self) -> bool {
        false
    }
    /// Starts a new presentation (a named .pptx) in `folder`, in Starbase Slides.
    #[allow(dead_code)] // card 293 S5: see new_file
    fn new_presentation(&self, _folder: &str) -> Result<(), String> {
        Err("Presentations can't be made here.".into())
    }
    /// Whether [`Store::open`] opens every kind of file itself (this computer's own files: Sheets,
    /// Docs, else the system's default app), instead of the Drive's preview or download.
    fn opens_any_file(&self) -> bool {
        false
    }
    /// Whether "View as photos" works here: a Starbase server's photo index (api/photos), not
    /// a folder on this computer.
    fn has_photos(&self) -> bool {
        false
    }
    /// The Starbase server the desktop app is connected to (remote.rs); None on this computer's
    /// own files.
    #[cfg(not(target_arch = "wasm32"))]
    fn server(&self) -> Option<starbase_connect::Server> {
        None
    }
    /// Whether loads are waiting for the server to answer again (crate::retrying, card 289).
    fn reconnecting(&self) -> bool {
        false
    }
    /// Whether the server now runs a newer Starbase than this page (card 289).
    fn updated(&self) -> bool {
        false
    }
    /// The × on "Starbase was updated".
    fn dismiss_update(&self) {}
}

/// The store the home screen uses (cheap to clone).
#[derive(Clone)]
pub(crate) struct Backend(pub Rc<dyn Store>);

impl Backend {
    /// The real store: the server over HTTP in the browser, the local folder on the desktop.
    pub(crate) fn disk() -> Backend {
        #[cfg(target_arch = "wasm32")]
        {
            Backend(Rc::new(crate::retrying::Retrying::new(Rc::new(ServerStore))))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Backend(Rc::new(crate::localstore::LocalStore::new(crate::localstore::default_root())))
        }
    }
}

#[cfg(not(test))]
impl Default for Backend {
    fn default() -> Backend {
        Backend::disk()
    }
}

/// Test builds: the default store never answers. The real one reads the disk on a thread of its
/// own and asks for a repaint at a random frame, which made kittests flaky on a loaded box (card
/// 342). A test that needs the disk asks for it with `Backend::disk()`.
#[cfg(test)]
impl Default for Backend {
    fn default() -> Backend {
        Backend(Rc::new(Silent))
    }
}

/// A store that never answers (the default in test builds; see above).
#[cfg(test)]
pub(crate) struct Silent;

#[cfg(test)]
impl Store for Silent {
    fn call(&self, _: &egui::Context, _: Method, _: &str, _: Option<Vec<u8>>, _: Done) {}
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

impl std::ops::Deref for Backend {
    type Target = dyn Store;
    fn deref(&self) -> &(dyn Store + 'static) {
        &*self.0
    }
}

/// Whether a file is a document (Starbase Docs) or a presentation (Starbase Slides) rather than
/// a spreadsheet.
/// The one table the server and the desktop share (card 340 slice 2, `starbase_templates::kinds`).
pub fn is_doc(name: &str) -> bool {
    starbase_templates::kinds::is_doc(name)
}

/// Whether the Docs page opens a file: a document, or a `.doc`/`.rtf` it reads and saves as a
/// `.docx` beside it (card 340 slice 2c). Not for pictures or thumbnails: those are `is_doc`.
pub fn opens_in_docs(name: &str) -> bool {
    starbase_templates::kinds::opens_in_docs(name)
}

/// Whether a file is a presentation (Starbase Slides, in the browser).
pub fn is_slides(name: &str) -> bool {
    starbase_templates::kinds::is_slides(name)
}

/// The desktop program that opens a file: Starbase Slides, Docs or Sheets.
#[cfg_attr(target_arch = "wasm32", allow(dead_code, reason = "the desktop's; the web opens pages"))]
pub fn program_for(name: &str) -> &'static str {
    starbase_templates::kinds::program_for(name)
}

/// The app logo the home screen shows for a file: Slides, Docs or Sheets (the program's own).
pub fn app_icon(name: &str) -> &'static str {
    starbase_templates::kinds::program_for(name)
}

/// Percent-encodes `s` for a URL query or path part, as JavaScript's `encodeURIComponent`.
pub(crate) fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Undoes [`enc`] (and `+` as a space, as in a form-encoded query).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                Ok(v) => {
                    out.push(v);
                    i += 3;
                    continue;
                }
                Err(_) => out.push(b'%'),
            },
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a workbook holds anything worth a file: a value or formula, a note, a chart or a
/// picture. Formatting alone (a format previewed on a blank sheet) doesn't count.
pub(crate) fn has_data(wb: &Workbook) -> bool {
    wb.sheets.iter().any(|s| {
        s.cells.iter().any(|(_, c)| c.formula.is_some() || !matches!(c.value, gridcraft_engine::core::Value::Empty))
            || !s.comments.is_empty()
            || !s.charts.is_empty()
            || !s.images.is_empty()
            || !s.shapes.is_empty()
    })
}

/// The workbook as .xlsx bytes, with Google Sheets' Clip put back in StarSheets' section of the
/// file (cells carry it while open: the server's and this tab's copies are read the same way).
pub(crate) fn xlsx(wb: &Workbook, name: &str) -> Result<Vec<u8>, String> {
    let mut wb = wb.clone();
    starsheets_sync::into_host(&mut wb);
    gridcraft_engine::io::save_bytes(&wb, name).map_err(|e| e.to_string())
}

/// What the page sends when it saves a spreadsheet itself, because live editing can't connect: for the
/// server's file `file` its own format, as the server's own save does (a .csv gets the open sheet), and an
/// .xlsx for one that isn't there yet. `Err`, in words, when that format can only be read: then nothing is sent.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn page_bytes(wb: &Workbook, file: Option<&str>) -> Result<Vec<u8>, String> {
    xlsx(wb, file.unwrap_or("book.xlsx"))
}

/// The server, on the same site as the web app.
#[cfg(target_arch = "wasm32")]
pub(crate) struct ServerStore;

#[cfg(target_arch = "wasm32")]
impl Store for ServerStore {
    fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
        self.call_if(ctx, method, url, body, None, done);
    }

    fn call_if(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, if_match: Option<String>, done: Done) {
        let (ctx, url) = (ctx.clone(), url.to_string());
        wasm_bindgen_futures::spawn_local(async move {
            done(crate::files::fetch(method, &url, body, if_match).await.map(|(s, _, b)| (s, b)));
            ctx.request_repaint();
        });
    }

    fn open(&self, id: &str, name: &str) -> Result<(), String> {
        // Files always open in a new tab, as from Google Drive, so the home screen stays where it was.
        if let Some(w) = web_sys::window() {
            let _ = w.open_with_url_and_target(&crate::files::file_url(id, name), "_blank");
        }
        Ok(())
    }

    fn new_file(&self, folder: &str, document: bool) -> Result<(), String> {
        let url = if document {
            crate::files::docs_url("", &format!("&folder={}", enc(folder)))
        } else {
            let path = web_sys::window().and_then(|w| w.location().pathname().ok()).unwrap_or_else(|| "/".into());
            format!("{path}?folder={}", enc(folder))
        };
        if let Some(w) = web_sys::window() {
            let _ = w.location().set_href(&url);
        }
        Ok(())
    }

    fn has_slides(&self) -> bool {
        true
    }

    fn has_photos(&self) -> bool {
        true
    }

    fn new_presentation(&self, folder: &str) -> Result<(), String> {
        if let Some(w) = web_sys::window() {
            let _ = w.location().set_href(&crate::files::slides_url("", &format!("&folder={}", enc(folder))));
        }
        Ok(())
    }

    fn pick_files(&self, got: GotFile) {
        // The Drive keeps any kind of file.
        crate::web::pick_any(got);
    }

    fn pick_one(&self, got: GotFile) {
        crate::web::pick_one(got);
    }

    fn pick_folder(&self, got: GotFile) {
        crate::web::pick_folder(got);
    }

    fn pick_media(&self, got: GotFile) {
        crate::web::pick_media(got);
    }

    fn paste_pictures(&self, from_key: bool, got: Box<dyn FnOnce(Pasted)>) {
        crate::web::paste_pictures(from_key, got);
    }

    fn clip_mark(&self, ctx: &egui::Context, text: &str, refused: Option<starbase_design::copy_out::Taken>) {
        crate::web::clip_mark(ctx, text, refused);
    }

    fn paste_catch(&self, on: bool) {
        crate::web::paste_catch(on);
    }

    fn can_read_clipboard(&self) -> bool {
        crate::web::can_read_clipboard()
    }

    fn download(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        crate::web::download_file(name, bytes)
    }

    fn setting(&self, key: &str) -> Option<String> {
        // Drive's view choices follow the signed-in person's account (card 142 slice 5).
        if let Some(v) = starbase_design::settings_view::read(key) {
            return v;
        }
        web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
    }

    fn set_setting(&self, key: &str, value: &str) {
        if starbase_design::settings_view::write(key, value) {
            return;
        }
        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = s.set_item(key, value);
        }
    }

    fn start_dir(&self) -> Option<String> {
        web_sys::UrlSearchParams::new_with_str(&web_sys::window()?.location().search().ok()?).ok()?.get("dir").filter(|d| !d.is_empty())
    }

    fn start_app(&self) -> Option<String> {
        let search = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("app").filter(|d| !d.is_empty())
    }

    fn take_binned(&self) -> Option<starbase_design::drive::Binned> {
        starbase_design::drive::take_binned()
    }

    fn start_new(&self) -> Option<String> {
        let w = web_sys::window()?;
        let search = w.location().search().ok()?;
        let kind = web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("new").filter(|k| !k.is_empty())?;
        let path = w.location().pathname().unwrap_or_else(|_| "/".into());
        if let Ok(h) = w.history() {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("{path}{}", without_param(&search, "new"))));
        }
        Some(kind)
    }

    fn open_here(&self, id: &str, name: &str) -> Result<(), String> {
        if let Some(w) = web_sys::window() {
            let _ = w.location().set_href(&crate::files::file_url(id, name));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{dec, enc, is_doc, is_slides, program_for};

    #[test]
    fn encodes_like_encode_uri_component() {
        assert_eq!(enc("a b/c&d=é"), "a%20b%2Fc%26d%3D%C3%A9");
        assert_eq!(enc("Budget (2).xlsx"), "Budget%20(2).xlsx");
        for s in ["a b/c&d=é", "100% sure", "x+y", ""] {
            assert_eq!(dec(&enc(s)), s);
        }
        assert_eq!(dec("50%"), "50%");
        assert_eq!(dec("a+b"), "a b");
    }

    #[test]
    fn documents_are_docx_and_odt() {
        assert!(is_doc("Letter.DOCX") && is_doc("notes.odt"));
        assert!(!is_doc("Budget.xlsx"));
        assert!(is_doc("Talk.PPTX") && is_slides("Talk.PPTX") && !is_slides("Letter.docx"));
        assert_eq!([program_for("Talk.pptx"), program_for("Letter.docx"), program_for("Budget.xlsx")], ["starslides", "stardocs", "starsheets"]);
    }
}

#[cfg(test)]
mod blank_sheet_tests {
    /// Card 293 test 28 (Sheets part): the blank spreadsheet the server makes (`api/new?kind=sheet`)
    /// opens with the same reader Sheets uses, as one empty sheet.
    #[test]
    fn the_servers_blank_spreadsheet_opens_in_sheets() {
        let bytes = starbase_templates::blank(starbase_templates::Kind::Spreadsheet);
        let (wb, _) = gridcraft_engine::io::open_bytes("Blank.xlsx", bytes).expect("blank .xlsx opens");
        assert_eq!(wb.sheets.len(), 1, "one sheet");
    }
}

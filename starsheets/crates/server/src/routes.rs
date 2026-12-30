//! Card 336: the server's route table, one row per route family.
//!
//! Slice S1 made the list; slice S2 makes the stages read it: the sign-in stage
//! ([`before_sign_in`]), the body limit ([`body`]), the list cache ([`changes_list`]) and the
//! lock log's route name ([`log_word`]) all look the request up here, so their old hand lists
//! are gone. The agreement tests (routes_tests.rs) keep a frozen copy of those hand lists and
//! prove the table still gives the same answers; the coverage test proves every first path word
//! the server answers has a row.
//!
//! Rows are tried in order and the first that matches wins, so a narrow row comes before the
//! family row it carves out of (`POST /api/avatar` before `/api/avatar/...`).
//!
//! A request with no row fails closed: it needs sign-in, gets the small body limit, any
//! non-GET still resets the list cache, and `gate` (gate.rs) refuses it (card 336 S5).

/// One piece of a path pattern (the words after `/api/`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seg {
    /// This exact word.
    Lit(&'static str),
    /// Any one word (an id, a token, a key).
    Any,
    /// Any number of words, none included. Only ever last.
    Rest,
}

/// Which module answers the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The desktop app's "allow this computer" page (devices.rs).
    Connect,
    /// Public links (publiclink.rs).
    Public,
    /// "New" popup files (newfile.rs).
    NewFile,
    /// New from a template: made as an upload of the template's file.
    Templates,
    /// The rest of the account family: words that have a row but no handler of their own
    /// (`dispatch::route` answers `None`: a signed-out person gets the sign-in check's 401, a
    /// signed-in one goes on to "no such route").
    Accounts,
    /// Sign-in, sign-up, sign-out, who-am-I, server info and first-owner setup (accounts/session.rs).
    Session,
    /// Library and folders: which folders show in My files, Drive and Photos, server folders given
    /// to accounts, home-screen start, link previews, Bin clean-up state, avatar, word list
    /// (accounts/library.rs).
    Library,
    /// Sign-up settings, two-step sign-in, a person's own settings and the people list (accounts/people.rs).
    People,
    /// Single sign-on: login, link, callback, unlink (accounts/sso.rs).
    Sso,
    /// Desktop-app sign-in and the list of connected desktop apps (accounts/device_api.rs).
    Devices,
    /// Settings > Storage (storage_api.rs).
    Storage,
    /// How each storage folder hears about outside changes (owner only; dispatch.rs).
    StorageWatch,
    Notes,
    ShareNotices,
    Drives,
    Grammar,
    ContentSearch,
    FindPath,
    PhotosLocked,
    Photos,
    Backup,
    /// Whether a new version is out (owner only; updatecheck.rs).
    Updates,
    /// "Add sheets" to a workbook (`add_sheets()` in media.rs).
    AddSheets,
    /// Per-file media: thumbnails, pictures, previews, playable copies, audio tags, zips.
    Media,
    /// `Store::route` (store.rs), behind `gate`.
    Store,
}

/// When the person must be known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignIn {
    /// Answered before the sign-in stage, with no account at all (public links, connect page).
    Open,
    /// Read before sign-in (`before_sign_in`): accounts and, while setting up, storage.
    Before,
    /// Refused until the person has signed in.
    Needed,
}

/// Which body limit applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// The public link's password form (4 KiB).
    Form,
    /// `SMALL_BYTES`.
    Small,
    /// A whole file (`MAX_BYTES`, one big body at a time).
    File,
    /// Picture edits and exports (`photos::edits::MAX_BODY`).
    PhotosEdit,
    /// A new avatar picture (`avatar::MAX_UPLOAD`).
    Avatar,
}

/// When the row can change what the Drive's file list shows (`listcache::may_change`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lists {
    /// Any request but a GET.
    OnWrite,
    /// A GET too (a document opened counts for Recent).
    AlsoOnRead,
    /// Card 390 S4c: a request that only reads, though it is not a GET (a question with a body,
    /// e.g. what Keep would do). It never counts as a change: not for the Drive's kept lists nor
    /// for the kept Look-alikes answer ([`is_change`]). Only on rows with named methods, each
    /// listed with this reason in `routes_tests::READS_ONLY` (a new row is `OnWrite`).
    ReadsOnly(&'static str),
}

/// The access check `gate` (gate.rs) runs before `Store::route`. Store routes only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// `files` and everything under one file (role on the file or the folder it goes in).
    Files,
    /// `folders/...`: role on the folder.
    Folders,
    /// `bin/...`: whose bin.
    Bin,
    /// `usage`: whose storage.
    Usage,
    /// Only `who` is set (transfers: a job is seen and cancelled by whoever started it).
    WhoOnly,
}

/// One route family.
#[derive(Clone, Copy, Debug)]
pub struct Route {
    /// Methods it answers; empty = any.
    pub methods: &'static [&'static str],
    pub path: &'static [Seg],
    pub owner: Owner,
    pub sign_in: SignIn,
    pub body: Body,
    pub lists: Lists,
    pub gate: Option<Gate>,
    /// Card 424: why it is answered from a page loaded for somebody else (signing in and out). `None`,
    /// what every constructor gives: such a page's write is refused (page_person.rs).
    pub any_page: Option<&'static str>,
}

impl Route {
    /// Whether this row answers `method` on `p` (the words after `/api/`).
    pub fn matches(&self, method: &str, p: &[String]) -> bool {
        (self.methods.is_empty() || self.methods.contains(&method)) && path_matches(self.path, p)
    }

    /// Whether this request can change the file list (`listcache::may_change`).
    pub fn changes_list(&self, method: &str) -> bool {
        match self.lists {
            Lists::ReadsOnly(_) => false,
            Lists::AlsoOnRead => true,
            Lists::OnWrite => method != "GET",
        }
    }
}

/// Card 390 S4c: whether a finished `/api/<p>` request counts as a change for the kept
/// Look-alikes answer (main.rs `handle_paths`): every method but GET, HEAD and OPTIONS, unless
/// its row only reads. No row: a change (fails closed).
pub fn is_change(method: &str, p: &[String]) -> bool {
    !matches!(method, "GET" | "HEAD" | "OPTIONS") && lookup(method, p).is_none_or(|r| !matches!(r.lists, Lists::ReadsOnly(_)))
}

fn path_matches(pattern: &[Seg], p: &[String]) -> bool {
    match (pattern.split_first(), p.split_first()) {
        (Some((Seg::Rest, _)), _) => true,
        (None, None) => true,
        (Some((Seg::Lit(w), more)), Some((x, rest))) => w == x && path_matches(more, rest),
        (Some((Seg::Any, more)), Some((_, rest))) => path_matches(more, rest),
        _ => false,
    }
}

/// The row for a request, the first that matches; None = no such route.
pub fn lookup(method: &str, p: &[String]) -> Option<&'static Route> {
    ROUTES.iter().find(|r| r.matches(method, p))
}

/// Whether the request is read before the sign-in stage (accounts, single sign-on and, while
/// setting up, storage). No row: no, it needs sign-in.
pub fn before_sign_in(method: &str, p: &[String]) -> bool {
    lookup(method, p).is_some_and(|r| r.sign_in == SignIn::Before)
}

/// Which body limit the request is read with (past the public links). No row: the small one.
pub fn body(method: &str, p: &[String]) -> Body {
    lookup(method, p).map_or(Body::Small, |r| r.body)
}

/// The rule `gate` judges the request by. None (no row, or a row that never reaches the store): it
/// is refused there.
pub fn gate(method: &str, p: &[String]) -> Option<Gate> {
    lookup(method, p)?.gate
}

/// Card 424: whether a page loaded for somebody else may still send this. No row: no.
pub fn any_page(method: &str, p: &[String]) -> bool {
    lookup(method, p).is_some_and(|r| r.sign_in == SignIn::Open || r.any_page.is_some())
}

/// Whether the request can change what the Drive's file list shows (`listcache`). No row: any
/// request but a GET can.
pub fn changes_list(method: &str, p: &[String]) -> bool {
    lookup(method, p).map_or(method != "GET", |r| r.changes_list(method))
}

/// The Photos route word the lock log may name after `/api/photos/` (card 312 S2b): the second
/// word of the Photos row the request matches, so it is never a file name or id. None for any
/// other request.
pub fn log_word(method: &str, p: &[String]) -> Option<&'static str> {
    let r = lookup(method, p)?;
    match r.path {
        [Lit("photos"), Lit(w), ..] if r.owner == Owner::Photos => Some(w),
        _ => None,
    }
}

use Seg::{Any, Lit, Rest};

const fn row(methods: &'static [&'static str], path: &'static [Seg], owner: Owner, sign_in: SignIn, body: Body) -> Route {
    Route { methods, path, owner, sign_in, body, lists: Lists::OnWrite, gate: None, any_page: None }
}

const fn store(methods: &'static [&'static str], path: &'static [Seg], body: Body, gate: Gate) -> Route {
    Route { methods, path, owner: Owner::Store, sign_in: SignIn::Needed, body, lists: Lists::OnWrite, gate: Some(gate), any_page: None }
}

const fn media(methods: &'static [&'static str], path: &'static [Seg]) -> Route {
    row(methods, path, Owner::Media, SignIn::Needed, Body::Small)
}

const fn photos(path: &'static [Seg]) -> Route {
    row(ANY, path, Owner::Photos, Needed, Small)
}

/// Card 390 S4c: a Photos POST that only reads (`Lists::ReadsOnly`, listed in
/// `routes_readonly_tests::READS_ONLY` with the same reason).
const fn photos_reads_only(path: &'static [Seg], why: &'static str) -> Route {
    Route { methods: POST, lists: Lists::ReadsOnly(why), ..photos(path) }
}

/// Card 424: a sign-in request, answered whoever's page it comes from.
const fn sign_in_row(path: &'static [Seg]) -> Route {
    Route { any_page: Some("signs a person in"), ..row(POST, path, Owner::Session, Before, Small) }
}

const GET: &[&str] = &["GET"];
const POST: &[&str] = &["POST"];
const PUT: &[&str] = &["PUT"];
const ANY: &[&str] = &[];

use Body::{Avatar, File, Form, PhotosEdit, Small};
use Owner::{Accounts, Devices, Library, People, Photos, Sso};
use SignIn::{Before, Needed, Open};

/// Every route family, in the order they are tried.
pub static ROUTES: &[Route] = &[
    // Answered before anything else, with no account.
    row(&["GET", "HEAD"], &[Lit("connect")], Owner::Connect, Open, Small),
    row(&["GET", "HEAD", "POST"], &[Lit("public"), Any, Rest], Owner::Public, Open, Form),
    row(POST, &[Lit("new")], Owner::NewFile, Needed, Small),
    // Accounts: these come before sign-in, with small bodies.
    // The first word alone decides "before sign-in", so each of these rows takes any words after
    // it. Their own handler is none (card 336 S4b-3b: it never answered 404 itself): those
    // requests go on, so signed out the sign-in check says 401 and signed in there is no route.
    // Card 336 S4a: the session arms each have their own narrow row (accounts/session.rs); the
    // family rows after them keep answering every other method and longer path as before.
    row(GET, &[Lit("info")], Owner::Session, Before, Small),
    sign_in_row(&[Lit("setup")]),
    sign_in_row(&[Lit("way-in")]),
    sign_in_row(&[Lit("signup")]),
    sign_in_row(&[Lit("login")]),
    // Not from any page: signing out belongs to the person whose page it is.
    row(POST, &[Lit("logout")], Owner::Session, Before, Small),
    row(POST, &[Lit("me")], Owner::Session, Before, Small),
    // Card 336 S4b-2: the people arms (accounts/people.rs), each as wide as its old arm; the family
    // rows below keep answering every other method and longer path as before.
    row(&["GET", "POST"], &[Lit("signup"), Lit("settings")], People, Before, Small),
    row(POST, &[Lit("me"), Lit("2fa"), Any], People, Before, Small),
    row(&["DELETE"], &[Lit("users"), Lit("2fa")], People, Before, Small),
    row(&["GET", "POST"], &[Lit("me"), Lit("settings")], People, Before, Small),
    row(POST, &[Lit("me"), Lit("appearance")], People, Before, Small),
    row(GET, &[Lit("users")], People, Before, Small),
    row(&["GET", "POST"], &[Lit("users"), Lit("removal")], People, Before, Small),
    row(&["DELETE"], &[Lit("users"), Lit("sso")], People, Before, Small),
    row(&["POST", "DELETE"], &[Lit("users")], People, Before, Small),
    row(POST, &[Lit("users"), Lit("password")], People, Before, Small),
    row(ANY, &[Lit("info"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("setup"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("way-in"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("signup"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("login"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("logout"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("me"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("users"), Rest], Accounts, Before, Small),
    // Card 336 S4b-3a: single sign-on and desktop-app sign-in (accounts/sso.rs, accounts/device_api.rs).
    // Each arm has its own row; the Rest rows keep answering every other method and longer path with
    // the same 404 the old `sso()` / `device_api()` gave (their last arm).
    row(GET, &[Lit("oidc"), Lit("login")], Sso, Before, Small),
    row(POST, &[Lit("oidc"), Lit("link")], Sso, Before, Small),
    row(GET, &[Lit("oidc"), Lit("callback")], Sso, Before, Small),
    row(POST, &[Lit("oidc"), Lit("unlink")], Sso, Before, Small),
    row(ANY, &[Lit("oidc"), Rest], Sso, Before, Small),
    row(POST, &[Lit("devices"), Lit("start")], Devices, Before, Small),
    row(POST, &[Lit("devices"), Lit("poll")], Devices, Before, Small),
    row(GET, &[Lit("devices"), Lit("code")], Devices, Before, Small),
    row(POST, &[Lit("devices"), Lit("approve")], Devices, Before, Small),
    row(&["GET", "DELETE"], &[Lit("devices")], Devices, Before, Small),
    row(ANY, &[Lit("devices"), Rest], Devices, Before, Small),
    row(GET, &[Lit("storage"), Lit("watch")], Owner::StorageWatch, Before, Small),
    row(ANY, &[Lit("storage"), Rest], Owner::Storage, Before, Small),
    // Accounts' settings: signed in.
    // Card 336 S4b-1: the library and folders arms (accounts/library.rs). Avatar and words answer
    // every method and path; the others have a narrow row per arm and the family row after it keeps
    // answering every other method as before (accounts/library.rs has no arm for them: no route).
    row(POST, &[Lit("avatar")], Library, Needed, Avatar),
    row(ANY, &[Lit("avatar"), Rest], Library, Needed, Small),
    row(ANY, &[Lit("words"), Rest], Library, Needed, Small),
    row(POST, &[Lit("library-folders")], Library, Needed, Small),
    row(ANY, &[Lit("library-folders")], Accounts, Needed, Small),
    row(&["GET", "POST", "PATCH", "DELETE"], &[Lit("library-paths"), Rest], Library, Needed, Small),
    row(ANY, &[Lit("library-paths"), Rest], Accounts, Needed, Small),
    row(&["GET", "PUT"], &[Lit("library-roots")], Library, Needed, Small),
    row(ANY, &[Lit("library-roots")], Accounts, Needed, Small),
    row(&["GET", "POST", "DELETE"], &[Lit("server-folders"), Rest], Library, Needed, Small),
    row(ANY, &[Lit("server-folders"), Rest], Accounts, Needed, Small),
    row(GET, &[Lit("home-start")], Library, Needed, Small),
    row(ANY, &[Lit("home-start")], Accounts, Needed, Small),
    row(&["GET", "POST"], &[Lit("link-preview"), Lit("settings")], Library, Needed, Small),
    row(GET, &[Lit("link-preview")], Library, Needed, Small),
    row(GET, &[Lit("link-preview"), Lit("image")], Library, Needed, Small),
    row(ANY, &[Lit("link-preview"), Rest], Accounts, Needed, Small),
    row(&["GET", "POST"], &[Lit("bin-purge")], Library, Needed, Small),
    row(ANY, &[Lit("bin-purge")], Accounts, Needed, Small),
    // Modules with their own records.
    row(PUT, &[Lit("notes"), Any], Owner::Notes, Needed, File),
    row(ANY, &[Lit("notes"), Rest], Owner::Notes, Needed, Small),
    row(ANY, &[Lit("share-notices")], Owner::ShareNotices, Needed, Small),
    row(ANY, &[Lit("drives"), Rest], Owner::Drives, Needed, Small),
    row(ANY, &[Lit("grammar")], Owner::Grammar, Needed, Small),
    row(ANY, &[Lit("content-search")], Owner::ContentSearch, Needed, Small),
    row(ANY, &[Lit("find-path")], Owner::FindPath, Needed, Small),
    row(ANY, &[Lit("photos"), Lit("edits"), Any], Photos, Needed, PhotosEdit),
    row(ANY, &[Lit("photos"), Lit("export"), Any], Photos, Needed, PhotosEdit),
    row(ANY, &[Lit("photos"), Lit("locked"), Rest], Owner::PhotosLocked, Needed, Small),
    // Photos' own route words: the lock log names these after `/api/photos/` (`log_word`).
    photos(&[Lit("photos"), Lit("albums"), Rest]),
    photos(&[Lit("photos"), Lit("background"), Rest]),
    photos(&[Lit("photos"), Lit("disable"), Rest]),
    // Card 390 S4c: the Look-alikes page sends one per group on screen; counted as a change it
    // made every next open work the whole answer out again.
    photos_reads_only(
        &[Lit("photos"), Lit("duplicates"), Lit("preview")],
        "what Keep would do, written nowhere: reads the copies, their details files and the index (keep_merge::preview_now)",
    ),
    photos(&[Lit("photos"), Lit("duplicates"), Rest]),
    photos(&[Lit("photos"), Lit("edits"), Rest]),
    photos(&[Lit("photos"), Lit("enable"), Rest]),
    photos(&[Lit("photos"), Lit("events"), Rest]),
    photos(&[Lit("photos"), Lit("export"), Rest]),
    photos(&[Lit("photos"), Lit("faces"), Rest]),
    photos(&[Lit("photos"), Lit("have"), Rest]),
    photos(&[Lit("photos"), Lit("info"), Rest]),
    photos(&[Lit("photos"), Lit("lookalikes"), Rest]),
    photos(&[Lit("photos"), Lit("map"), Rest]),
    photos(&[Lit("photos"), Lit("people"), Rest]),
    photos(&[Lit("photos"), Lit("places"), Rest]),
    photos(&[Lit("photos"), Lit("rotate"), Rest]),
    photos(&[Lit("photos"), Lit("scan"), Rest]),
    photos(&[Lit("photos"), Lit("shared"), Rest]),
    photos(&[Lit("photos"), Lit("status"), Rest]),
    photos_reads_only(
        &[Lit("photos"), Lit("tags"), Lit("describe")],
        "ranks the asker's own pictures by a phrase: reads the index; the phrase model and its answers are kept in memory only (tags_api::describe)",
    ),
    photos(&[Lit("photos"), Lit("tags"), Rest]),
    photos(&[Lit("photos"), Lit("thumb"), Rest]),
    photos(&[Lit("photos"), Lit("tiles"), Rest]),
    // Any other Photos word: answered (or refused) by photos/routes.rs, never named in the log.
    photos(&[Lit("photos"), Rest]),
    // Backup answers `backup` and `backup/<word>`; anything longer has no row (the store's 404).
    row(ANY, &[Lit("backup")], Owner::Backup, Needed, Small),
    row(ANY, &[Lit("backup"), Any], Owner::Backup, Needed, Small),
    row(&["GET", "POST"], &[Lit("updates")], Owner::Updates, Needed, Small),
    row(POST, &[Lit("updates"), Lit("away")], Owner::Updates, Needed, Small),
    row(POST, &[Lit("updates"), Lit("look")], Owner::Updates, Needed, Small),
    // Per-file media and add-sheets, answered before the gate.
    row(POST, &[Lit("files"), Any, Lit("add-sheets")], Owner::AddSheets, Needed, File),
    media(&["GET", "PUT"], &[Lit("files"), Any, Lit("thumb")]),
    media(GET, &[Lit("files"), Any, Lit("picture")]),
    media(GET, &[Lit("files"), Any, Lit("preview")]),
    media(&["GET", "POST"], &[Lit("files"), Any, Lit("playable")]),
    media(GET, &[Lit("files"), Any, Lit("playable"), Lit("raw")]),
    media(GET, &[Lit("files"), Any, Lit("tags")]),
    media(GET, &[Lit("files"), Any, Lit("cover")]),
    media(GET, &[Lit("files"), Any, Lit("raw")]),
    media(&["GET", "POST"], &[Lit("zip")]),
    // New from a template: rewritten to `POST files` (an upload of the template's file).
    Route {
        methods: POST,
        path: &[Lit("templates"), Any],
        owner: Owner::Templates,
        sign_in: Needed,
        body: Small,
        lists: Lists::OnWrite,
        gate: Some(Gate::Files),
        any_page: None,
    },
    // The Drive's store, behind `gate`.
    store(POST, &[Lit("files")], File, Gate::Files),
    store(PUT, &[Lit("files"), Lit("uploads"), Any], File, Gate::Files),
    store(PUT, &[Lit("files"), Any], File, Gate::Files),
    // Card 340 S2d: a `.doc`/`.rtf`'s first Save in Docs carries the whole `.docx`.
    store(POST, &[Lit("files"), Any, Lit("docx")], File, Gate::Files),
    // Opening a document (a GET) counts for Recent, so it can change the list too.
    Route { lists: Lists::AlsoOnRead, ..store(ANY, &[Lit("files"), Any], Small, Gate::Files) },
    store(ANY, &[Lit("files"), Rest], Small, Gate::Files),
    store(ANY, &[Lit("folders"), Rest], Small, Gate::Folders),
    store(ANY, &[Lit("bin"), Rest], Small, Gate::Bin),
    store(ANY, &[Lit("transfers"), Rest], Small, Gate::WhoOnly),
    store(ANY, &[Lit("usage"), Rest], Small, Gate::Usage),
];

/// Card 336 S5: whether every row the store answers names the rule it is judged by.
pub(crate) const fn store_rows_name_a_rule(rows: &[Route]) -> bool {
    let mut i = 0;
    while i < rows.len() {
        if matches!(rows[i].owner, Owner::Store) && rows[i].gate.is_none() {
            return false;
        }
        i += 1;
    }
    true
}
// Checked while building: a store row without a rule does not compile.
const _: () = assert!(store_rows_name_a_rule(ROUTES), "a store row in ROUTES names no gate rule");

#[cfg(test)]
#[path = "routes_readonly_tests.rs"]
pub(crate) mod readonly_tests;

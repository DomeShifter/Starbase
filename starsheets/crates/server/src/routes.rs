//! Card 336: the server's route table, one row per route family.
//!
//! Slice S1: the list only. `handle` (main.rs) still decides everything by hand; the agreement
//! tests (routes_tests.rs) prove that each row gives the same answers as today's stages
//! (`before_sign_in`, `takes_a_file`, the body limit, `listcache::may_change`), and the coverage
//! test proves every first path word the server answers has a row. Later slices make the stages
//! read this list instead of their own hand lists, so a new endpoint is added in one place.
//!
//! Rows are tried in order and the first that matches wins, so a narrow row comes before the
//! family row it carves out of (`POST /api/avatar` before `/api/avatar/...`).
// Card 336 S1: nothing outside the tests reads the rows yet (S2 makes the stages read them).
#![cfg_attr(not(test), allow(dead_code))]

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
    /// `accounts()` in main.rs (sign-in, people, settings, devices, single sign-on).
    Accounts,
    /// Settings > Storage (`storage()` in main.rs).
    Storage,
    Notes,
    ShareNotices,
    Drives,
    Grammar,
    ContentSearch,
    FindPath,
    PhotosLocked,
    Photos,
    Backup,
    /// "Add sheets" to a workbook (`add_sheets()` in main.rs).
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
}

/// The access check `gate` (main.rs) runs before `Store::route`. Store routes only.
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
}

impl Route {
    /// Whether this row answers `method` on `p` (the words after `/api/`).
    pub fn matches(&self, method: &str, p: &[String]) -> bool {
        (self.methods.is_empty() || self.methods.contains(&method)) && path_matches(self.path, p)
    }

    /// Whether this request can change the file list (`listcache::may_change`).
    pub fn changes_list(&self, method: &str) -> bool {
        method != "GET" || self.lists == Lists::AlsoOnRead
    }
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

use Seg::{Any, Lit, Rest};

const fn row(methods: &'static [&'static str], path: &'static [Seg], owner: Owner, sign_in: SignIn, body: Body) -> Route {
    Route { methods, path, owner, sign_in, body, lists: Lists::OnWrite, gate: None }
}

const fn store(methods: &'static [&'static str], path: &'static [Seg], body: Body, gate: Gate) -> Route {
    Route { methods, path, owner: Owner::Store, sign_in: SignIn::Needed, body, lists: Lists::OnWrite, gate: Some(gate) }
}

const fn media(methods: &'static [&'static str], path: &'static [Seg]) -> Route {
    row(methods, path, Owner::Media, SignIn::Needed, Body::Small)
}

const GET: &[&str] = &["GET"];
const POST: &[&str] = &["POST"];
const PUT: &[&str] = &["PUT"];
const ANY: &[&str] = &[];

use Body::{Avatar, File, Form, PhotosEdit, Small};
use Owner::{Accounts, Photos};
use SignIn::{Before, Needed, Open};

/// Every route family, in the order they are tried.
pub static ROUTES: &[Route] = &[
    // Answered before anything else, with no account.
    row(&["GET", "HEAD"], &[Lit("connect")], Owner::Connect, Open, Small),
    row(&["GET", "HEAD", "POST"], &[Lit("public"), Any, Rest], Owner::Public, Open, Form),
    row(POST, &[Lit("new")], Owner::NewFile, Needed, Small),
    // Accounts: these come before sign-in, with small bodies.
    row(ANY, &[Lit("info")], Accounts, Before, Small),
    row(ANY, &[Lit("setup")], Accounts, Before, Small),
    row(ANY, &[Lit("signup"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("login")], Accounts, Before, Small),
    row(ANY, &[Lit("logout")], Accounts, Before, Small),
    row(ANY, &[Lit("me"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("users"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("oidc"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("devices"), Rest], Accounts, Before, Small),
    row(ANY, &[Lit("storage"), Rest], Owner::Storage, Before, Small),
    // Accounts' settings: signed in.
    row(POST, &[Lit("avatar")], Accounts, Needed, Avatar),
    row(ANY, &[Lit("avatar"), Rest], Accounts, Needed, Small),
    row(ANY, &[Lit("words"), Rest], Accounts, Needed, Small),
    row(ANY, &[Lit("library-folders")], Accounts, Needed, Small),
    row(ANY, &[Lit("library-paths"), Rest], Accounts, Needed, Small),
    row(ANY, &[Lit("library-roots")], Accounts, Needed, Small),
    row(ANY, &[Lit("server-folders"), Rest], Accounts, Needed, Small),
    row(ANY, &[Lit("home-start")], Accounts, Needed, Small),
    row(ANY, &[Lit("link-preview"), Rest], Accounts, Needed, Small),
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
    row(ANY, &[Lit("photos"), Rest], Photos, Needed, Small),
    row(ANY, &[Lit("backup"), Rest], Owner::Backup, Needed, Small),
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
    },
    // The Drive's store, behind `gate`.
    store(POST, &[Lit("files")], File, Gate::Files),
    store(PUT, &[Lit("files"), Lit("uploads"), Any], File, Gate::Files),
    store(PUT, &[Lit("files"), Any], File, Gate::Files),
    // Opening a document (a GET) counts for Recent, so it can change the list too.
    Route { lists: Lists::AlsoOnRead, ..store(ANY, &[Lit("files"), Any], Small, Gate::Files) },
    store(ANY, &[Lit("files"), Rest], Small, Gate::Files),
    store(ANY, &[Lit("folders"), Rest], Small, Gate::Folders),
    store(ANY, &[Lit("bin"), Rest], Small, Gate::Bin),
    store(ANY, &[Lit("transfers"), Rest], Small, Gate::WhoOnly),
    store(ANY, &[Lit("usage"), Rest], Small, Gate::Usage),
];

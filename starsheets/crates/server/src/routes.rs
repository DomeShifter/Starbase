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
// Card 336 S1 tests-first: the table is still empty, so nothing builds its rows.
#![allow(dead_code)]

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

/// Every route family, in the order they are tried.
pub static ROUTES: &[Route] = &[];

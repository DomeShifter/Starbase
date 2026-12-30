//! Card 185 (test foundations, slice 1): ONE way for a test to make a server, instead of each test
//! file writing out every field of `App` by hand (a new field meant editing 30 files).
//!
//! `TestApp::new().build()` is a server with sign-in on, people's own folders on, 3 versions
//! kept, in a fresh temporary folder. Background work a test did not ask for stays off: Photos
//! (started by any upload or share) does not watch the folder with inotify unless the test calls
//! `.background(true)`. Test-only (the module is `cfg(test)` in main.rs); the shipped server
//! never builds an App this way.
//!
//! Still shared between test Apps (later slices): the store lock (`store::LOCK`) and the
//! process-wide caches.
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::updatecheck::GitHub;
use crate::{App, Shared, live, oidc, store};

pub(crate) struct TestApp {
    name: &'static str,
    auth: bool,
    background: bool,
    oidc: Option<oidc::Config>,
    site: Option<std::path::PathBuf>,
    github: GitHub,
}

/// Card 713: no test asks the real GitHub. Nobody listens here.
fn no_github() -> GitHub {
    GitHub::fake("http://127.0.0.1:1", Duration::from_secs(1))
}

impl TestApp {
    pub(crate) fn new() -> TestApp {
        TestApp { name: "test", auth: true, background: false, oidc: None, site: None, github: no_github() }
    }

    /// The web apps' folder (`App::site`); none by default.
    pub(crate) fn site(mut self, dir: std::path::PathBuf) -> TestApp {
        self.site = Some(dir);
        self
    }

    /// Names the temporary folder (`starsheets-<name>-<random>`), so a left-over one says whose it is.
    pub(crate) fn named(mut self, name: &'static str) -> TestApp {
        self.name = name;
        self
    }

    /// Sign-in (and people's own folders) on or off; on by default.
    pub(crate) fn auth(mut self, on: bool) -> TestApp {
        self.auth = on;
        self
    }

    /// Single sign-on through this identity provider.
    pub(crate) fn oidc(mut self, cfg: oidc::Config) -> TestApp {
        self.oidc = Some(cfg);
        self
    }

    /// The server that stands in for GitHub (updatecheck.rs); by default there is none.
    pub(crate) fn github(mut self, github: GitHub) -> TestApp {
        self.github = github;
        self
    }

    /// Background work as the real server does it (Photos' file watcher); off by default.
    pub(crate) fn background(mut self, on: bool) -> TestApp {
        self.background = on;
        self
    }

    /// Card 380: the folder belongs to the App and is deleted when the last copy of it goes.
    pub(crate) fn build(self) -> Shared {
        let tmp = tempfile::Builder::new().prefix(&format!("starsheets-{}-", self.name)).tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let store = store::Store { root: dir.clone(), keep: 3, spaces: self.auth };
        std::fs::create_dir_all(store.meta()).unwrap();
        if self.background {
            crate::photos::watcher_for(&store.root);
        }
        Arc::new(App {
            store,
            base: dir,
            lock: &store::LOCK,
            location: "here".into(),
            auth: self.auth,
            site: self.site,
            rooms: live::Rooms::default(),
            imports: Default::default(),
            oidc: self.oidc.map(|c| Arc::new(oidc::Oidc::new(c))),
            github: self.github,
            bodies: Default::default(),
            tmp: Some(tmp),
        })
    }
}

thread_local! {
    /// Card 380: the folders `temp_folder` made on this thread, deleted when the thread ends.
    static FOLDERS: RefCell<Vec<tempfile::TempDir>> = const { RefCell::new(Vec::new()) };
}

/// Card 335: whether this is the process in which the test `name` of `module` (`module_path!()`)
/// runs alone. Some of the server's counts are one per process (the kept lists' change count, the
/// failed reads), and a server is one process; the tests are thousands in one, so a test that
/// checks something is KEPT sees the others'.
/// In the shared process this runs the test again on its own, fails if that fails or ran nothing,
/// and gives false: the caller then returns.
pub(crate) fn alone(module: &str, name: &str) -> bool {
    const ALONE: &str = "STARBASE_TEST_ALONE";
    let full = module.split_once("::").map_or_else(|| name.to_string(), |(_, inner)| format!("{inner}::{name}"));
    if std::env::var(ALONE).is_ok_and(|v| v == full) {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([full.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ALONE, &full)
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && said.contains("test result: ok. 1 passed"), "{full}, alone in its process ({}):\n{said}", out.status);
    false
}

/// Card 380: a fresh temporary folder (`<prefix>-<random>`) for a test that only needs a path.
/// It is deleted when the thread that asked for it ends (each test runs on a thread of its own),
/// so a test needs no clean-up of its own. Errors while deleting are ignored. Ask for it on the
/// test's own thread, not on a short-lived thread whose folder the test still uses afterwards.
pub(crate) fn temp_folder(prefix: &str) -> PathBuf {
    let dir = tempfile::Builder::new().prefix(&format!("{prefix}-")).tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut dir = Some(dir);
    let _ = FOLDERS.try_with(|f| f.borrow_mut().push(dir.take().expect("set above")));
    if let Some(d) = dir {
        // The thread is already shutting down: nothing will delete it later, keep it as before.
        let _ = d.keep();
    }
    path
}

/// Card 335: an App around a store a test already built (its own folder, `keep`, `spaces`).
/// `App::for_test(store).build()` is what every hand-written `App { .. }` literal used to be:
/// base = the store's folder, sign-in on, location "here", no site, no single sign-on, the
/// shared store lock. Setters cover the fields tests actually vary.
pub(crate) struct AppBuilder {
    store: store::Store,
    base: Option<std::path::PathBuf>,
    lock: &'static crate::lockstat::TimedMutex,
    auth: bool,
    location: String,
}

impl App {
    pub(crate) fn for_test(store: store::Store) -> AppBuilder {
        AppBuilder { store, base: None, lock: &store::LOCK, auth: true, location: "here".into() }
    }
}

impl AppBuilder {
    /// The folder the server was given, when it is not the store's own folder.
    pub(crate) fn base(mut self, dir: std::path::PathBuf) -> AppBuilder {
        self.base = Some(dir);
        self
    }

    /// A store lock of its own, for a test that must not share the process-wide one.
    pub(crate) fn lock(mut self, lock: &'static crate::lockstat::TimedMutex) -> AppBuilder {
        self.lock = lock;
        self
    }

    /// The server's location text (default "here").
    pub(crate) fn location(mut self, text: String) -> AppBuilder {
        self.location = text;
        self
    }

    /// Sign-in on (default) or off.
    pub(crate) fn auth(mut self, on: bool) -> AppBuilder {
        self.auth = on;
        self
    }

    pub(crate) fn build(self) -> App {
        App {
            base: self.base.unwrap_or_else(|| self.store.root.clone()),
            store: self.store,
            lock: self.lock,
            location: self.location,
            auth: self.auth,
            site: None,
            rooms: live::Rooms::default(),
            imports: Default::default(),
            oidc: None,
            github: no_github(),
            bodies: Default::default(),
            tmp: None,
        }
    }
}

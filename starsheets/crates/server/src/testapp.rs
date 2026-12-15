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
use std::sync::Arc;

use crate::{App, Shared, live, oidc, store};

pub(crate) struct TestApp {
    name: &'static str,
    auth: bool,
    background: bool,
    oidc: Option<oidc::Config>,
    site: Option<std::path::PathBuf>,
}

impl TestApp {
    pub(crate) fn new() -> TestApp {
        TestApp { name: "test", auth: true, background: false, oidc: None, site: None }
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

    /// Background work as the real server does it (Photos' file watcher); off by default.
    pub(crate) fn background(mut self, on: bool) -> TestApp {
        self.background = on;
        self
    }

    pub(crate) fn build(self) -> Shared {
        let dir = std::env::temp_dir().join(format!("starsheets-{}-{}", self.name, store::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let store = store::Store { root: dir.clone(), keep: 3, spaces: self.auth };
        std::fs::create_dir_all(store.meta()).unwrap();
        if !self.background {
            crate::photos::no_watcher_for(&store.root);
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
        })
    }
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
        }
    }
}

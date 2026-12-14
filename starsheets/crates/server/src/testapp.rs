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

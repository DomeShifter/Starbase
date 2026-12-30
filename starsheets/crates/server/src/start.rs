//! Starting and stopping the server: `serve` (reads the settings, finishes what a stop cut off,
//! starts the background jobs, listens, and saves at a stop), the jobs that run on a clock, and
//! the program's small commands (`healthcheck`, `photos-decisions`, `way-in`).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::store::Store;
use crate::{App, Shared, chosen_root, env, router, setting};
use crate::{
    auth, backup, backup_notice, changesource, drives, folderlive, imports, kanbanbin, listcache, live, log, mounts, notes, oidc, photos, spaces,
    start_check, store, storemove, updatecheck,
};

/// Card 187: requests use the file ids kept in memory, so files put in or taken out by hand (over
/// the network share) are found by a walk every few minutes (`STARBASE_REWALK_SECS`, default 180,
/// 0 = never). The walk and its checks run WITHOUT the store lock and at idle disk priority; only
/// a merge no write overtook is applied under it ([`store::Store::rewalk_unlocked`], card 344).
fn rewalk_in_background(app: Shared) {
    let secs = std::env::var("STARBASE_REWALK_SECS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(180);
    if secs == 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("rewalk".into()).spawn(move || {
        // Idle I/O class for this thread only (ioprio_set, IOPRIO_WHO_PROCESS with tid 0 = me).
        // SAFETY: a plain syscall with integer arguments; failure only leaves the default priority.
        unsafe {
            libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
        }
        loop {
            std::thread::sleep(std::time::Duration::from_secs(secs));
            // Card 344 S1: the walk and every disk check run without the store lock; under it
            // only "did the ids change meanwhile?" and, if something changed, the saves.
            match app.store.rewalk_unlocked(app.lock) {
                Ok(true) => {
                    // After the lock is let go (the merge's saves are on disk by then): a list
                    // built in that instant is only as old as the hand change it missed.
                    listcache::changed();
                    // Files added, moved or gone by hand: the kept Look-alikes answers too.
                    // Card 390 S4a: counted as a walk, apart from requests (the `served` line).
                    photos::lookalike_cache::walked(&app.store.root);
                }
                Ok(false) => {}
                Err(e) => eprintln!("background walk: {e}"),
            }
        }
    });
}

/// Card 148 step 0: the Bin clean-up, once an hour (first at start-up), on its own thread so its
/// idle disk priority never sticks to a shared worker. Each run is logged.
async fn bin_purge_schedule(app: Shared) {
    let mut tick = tokio::time::interval(store::purge::PURGE_EVERY);
    loop {
        tick.tick().await;
        let app2 = app.clone();
        let _ = crate::lockstat::spawn_blocking(move || {
            let run = app2.store.purge_bins(store::now() as i64);
            // Card 547: the room that deleting needs when the disk is full.
            app2.store.keep_room(false);
            if run.first || run.paused || !run.purged.is_empty() || !run.failed.is_empty() {
                log::note(&app2.store, &run.summary());
            }
        })
        .await;
    }
}

/// Checks once a minute whether a scheduled backup is due (backup::due) and makes it.
async fn backup_schedule(app: Shared) {
    let began = std::time::Instant::now();
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tick.tick().await;
        let app2 = app.clone();
        let _ = crate::lockstat::spawn_blocking(move || {
            if backup::running(&app2.base) || !backup::due(&backup::load(&app2.base), &jiff::Zoned::now(), began.elapsed()) {
                return;
            }
            let Ok(run) = backup::start(&app2.base) else { return };
            let r = run.run(&app2.base, &app2.store.root, "daily");
            log::note(&app2.store, &format!("backup (daily): {}", r.unwrap_or_else(|e| format!("FAILED: {e}"))));
        })
        .await;
    }
}

/// Starts the folder change source (changesource.rs) for My files and every server folder: a
/// change reported in one drops the kept file lists of the store (listcache.rs).
fn start_change_source(store: &Store) {
    let mut specs = vec![changesource::RootSpec { label: "My files".into(), path: store.root.clone(), must_be_mount: false }];
    let mut rel = vec![String::new()];
    for f in mounts::server_folders(store) {
        specs.push(changesource::RootSpec { label: f.path.clone(), path: store.root.join(&f.path), must_be_mount: true });
        rel.push(f.path);
    }
    let root = store.root.clone();
    let on_change: changesource::OnChange = Arc::new(move |i: usize, folder: &str| {
        let base = rel.get(i).map_or("", String::as_str);
        let full = if base.is_empty() {
            folder.to_string()
        } else if folder.is_empty() {
            base.to_string()
        } else {
            store::join(base, folder)
        };
        listcache::folder_changed(&root, &full);
        // Card 296: open tabs showing that folder read it again.
        folderlive::folder_changed(&root, &full);
    });
    // Watching a big local tree folder by folder takes a while: not before the server answers.
    let started = std::thread::Builder::new().name("changesource-start".into()).spawn(move || {
        let source = changesource::ChangeSource::start(specs, changesource::Config::default(), changesource::probe, on_change);
        for r in source.status() {
            println!("Folder changes: {}: {:?} ({})", r.label, r.method, r.reason);
        }
        let _ = changesource::SOURCE.set(source);
    });
    if let Err(e) = started {
        eprintln!("Folder changes: not watched ({e})");
    }
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

/// `starsheets-server healthcheck`: exits 0 when the server on PORT answers /healthz
/// (for Docker's HEALTHCHECK; the image has no curl or wget).
fn healthcheck() -> ! {
    use std::io::{Read, Write};
    let port = env("PORT", "8080");
    let ok = std::net::TcpStream::connect_timeout(&format!("127.0.0.1:{port}").parse().expect("port"), Duration::from_secs(4))
        .and_then(|mut s| {
            s.set_read_timeout(Some(Duration::from_secs(4)))?;
            s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
            let mut buf = [0u8; 16];
            let n = s.read(&mut buf)?;
            Ok(buf[..n].starts_with(b"HTTP/1.1 200") || buf[..n].starts_with(b"HTTP/1.0 200"))
        })
        .unwrap_or(false);
    std::process::exit(if ok { 0 } else { 1 })
}

/// `starsheets-server photos-decisions --dry-run --index PATH` (card 332): the decision move's
/// export and check on an in-memory copy of a photo index file; prints the counts, skipped items
/// and the result, writes nothing. Exit 0 = the check passed, 1 = it failed or couldn't run.
pub(crate) fn photos_decisions() -> ! {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let path = a.iter().position(|x| x == "--index").and_then(|i| a.get(i + 1));
    let Some(path) = path.filter(|_| a.iter().any(|x| x == "--dry-run")) else {
        eprintln!(
            "usage: starsheets-server photos-decisions --dry-run --index PATH  (PATH: a checkpointed COPY of the photo index; nothing is written)"
        );
        std::process::exit(2)
    };
    match photos::decisions_move::dry_run(std::path::Path::new(path)) {
        Ok(r) => {
            print!("{}", r.text());
            std::process::exit(if r.ok() { 0 } else { 1 })
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    }
}

const HELP: &str = "usage: starsheets-server [command]

without a command      starts the server
way-in [username]      makes a one-time code for an owner who can't sign in (docs/install/docker.md)
healthcheck            says by its exit code whether the server here answers
photos-decisions       checks a copy of the photo index";

/// A first word that is no command: the help, and nothing is started.
pub(crate) fn help(word: &str) -> ! {
    if matches!(word, "help" | "--help" | "-h") {
        println!("{HELP}");
        std::process::exit(0)
    }
    eprintln!("starsheets-server has no command {word:?}. Nothing was started.\n\n{HELP}");
    std::process::exit(2)
}

/// Whether people sign in here (STARBASE_AUTH).
fn sign_in_on() -> bool {
    !matches!(env("STARBASE_AUTH", "on").trim().to_lowercase().as_str(), "off" | "false" | "0" | "no")
}

/// The folder the files are in: `base`, or the one chosen inside it (`.starsheets-root`).
fn root_in(base: &std::path::Path) -> PathBuf {
    match chosen_root(base) {
        Some(sub) if !sub.is_empty() => base.join(sub),
        _ => base.to_path_buf(),
    }
}

/// `starsheets-server way-in [username]` (way_in.rs), beside the running server: it only looks at
/// the server's files and leaves the code's own file there.
pub(crate) fn way_in() -> ! {
    let names: Vec<String> = std::env::args().skip(2).collect();
    if names.len() > 1 || names.iter().any(|n| n.starts_with('-')) {
        eprintln!("usage: starsheets-server way-in [username]");
        std::process::exit(2)
    }
    let store = Store { root: root_in(&PathBuf::from(env("STORE", "/data"))), keep: 0, spaces: sign_in_on() };
    match crate::way_in::command(&store, names.first().map(String::as_str)) {
        Ok(said) => println!("{said}"),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1)
        }
    }
    std::process::exit(0)
}

/// What a stop cut off is finished, before anything walks the folders. Call under the store lock.
pub(crate) fn finish_stopped(store: &Store) {
    // Card 702: files hidden by an earlier version that stopped half way come back first.
    for line in spaces::put_back(store) {
        println!("{line}");
    }
    // Card 276: id-list lines a crash left in a journal go into the file before anything reads it.
    match store.fold_journals() {
        Ok(0) => {}
        Ok(n) => println!("Folded {n} journal(s) into their files."),
        Err(e) => eprintln!("Could not fold the journals: {e}"),
    }
    // Card 694: before anything walks, or the files would get new ids.
    spaces::finish_removals(store);
    // Card 277: empty name placeholders a stop left (journaled, still untouched) go first.
    match store.sweep_claims() {
        0 => {}
        n => println!("Removed {n} empty placeholder(s) a stop left behind."),
    }
    // Moves/copies a restart cut off: finished or rolled back by their recorded state (card 179).
    store.recover_transfers();
    // Card 303 S3: a shared drive delete a stop cut short is finished.
    drives::finish_deletes(store);
    // Many-file jobs (card 189) carry on from the chunk a restart cut off.
    store.recover_batches();
    // Uploads in pieces nobody carried on for a day (card 193).
    let n = store.sweep_upload_records();
    if n > 0 {
        println!("Removed {n} unfinished upload(s) left for over a day.");
    }
}

/// What the log says about the accounts at the start, and whether there are none yet (card
/// 518: when they can't be read, that is what it says).
pub(crate) fn accounts_said(store: &Store) -> (String, bool) {
    match auth::load_to_change(store) {
        Ok(users) if users.is_empty() => {
            let code = match auth::given_setup_code() {
                Some(_) => "the setup code set in STARBASE_PASSWORD.".to_string(),
                None => format!("this setup code: {}", auth::setup_code(store)),
            };
            let had = start_check::HAD_ACCOUNTS;
            (
                format!("No accounts yet. Open Starbase and create the owner account with {code}\n{had}: make no account, connect or copy it first."),
                true,
            )
        }
        Ok(users) => (format!("Sign-in is on ({} accounts).", users.len()), false),
        Err(_) => (
            format!(
                "Sign-in is on. The accounts can't be read right now: nobody can sign in until they can. If this stays, put a good copy of {} back, for example from a backup.",
                auth::users_path(store).display()
            ),
            false,
        ),
    }
}

/// Files from before accounts go into people's own folders, or the server doesn't start.
fn into_own_folders(store: &Store) {
    let moved = {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        spaces::migrate(store)
    };
    match moved {
        Ok(0) => {}
        Ok(n) => println!("Moved {n} files and folders into people's own folders (once, for accounts)."),
        Err(e) if e.to_string() == spaces::ACCOUNTS_UNREAD => {
            eprintln!("Starbase can't start: {}", spaces::both_lists(store));
            std::process::exit(1);
        }
        Err(e) if e.to_string().starts_with(spaces::OWN_FOLDERS) => {
            eprintln!("Starbase can't start: {e}");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("Starbase can't start: the files from before accounts can't go into people's own folders. {e}");
            std::process::exit(1);
        }
    }
}

#[tokio::main]
pub(crate) async fn serve() {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        healthcheck();
    }
    backup_notice::mark_start();
    let base = PathBuf::from(env("STORE", "/data"));
    // Card 331 B4: finishes or rolls back a storage-folder move from its journal phase (the
    // state table at the top of storemove.rs).
    if let Some(said) = storemove::recover(&base) {
        println!("{said}");
    }
    let auth = sign_in_on();
    // Card 702: before anything is read or written there.
    let mut said = Vec::new();
    let checked = start_check::check(&base, auth, &mut said);
    for line in said {
        println!("{line}");
    }
    let root = checked.unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(1)
    });
    let store = Store { root, keep: env("KEEP", "100").parse().unwrap_or(100), spaces: auth };
    {
        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        finish_stopped(&store);
    }
    let port: u16 = env("PORT", "8080").parse().unwrap_or(8080);
    if let Some(why) = auth::given_setup_code().and_then(|c| auth::weak_setup_code(&c)) {
        eprintln!("{why}");
        std::process::exit(1);
    }
    let site = Some(env("SITE", "")).filter(|s| !s.is_empty()).map(PathBuf::from);
    let oidc = match oidc::Config::from(setting) {
        Ok(c) => c.map(|c| Arc::new(oidc::Oidc::new(c))),
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    };
    if let Some(o) = &oidc {
        for w in o.cfg.warnings() {
            eprintln!("{w}");
        }
        if auth {
            println!("Single sign-on: {}.", o.cfg.issuer);
            let o = o.clone();
            crate::lockstat::spawn_blocking(move || match o.check() {
                Ok(()) => println!("Single sign-on: the identity provider answered."),
                Err(why) => {
                    eprintln!("Single sign-on: {why}. Sign-in through it won't work until this is fixed (it is tried again at each sign-in).")
                }
            });
        } else {
            println!("Single sign-on is set, but sign-in is off (STARBASE_AUTH=off), so it isn't used.");
        }
    }
    let import_index = imports::ImportIndex::load(&store);
    let app = Arc::new(App {
        store,
        base,
        lock: &store::LOCK,
        location: env("LOCATION", "the server"),
        auth,
        site,
        rooms: live::Rooms::default(),
        imports: import_index,
        oidc,
        github: updatecheck::GitHub::real(),
        bodies: Default::default(),
        #[cfg(test)]
        tmp: None,
    });
    rewalk_in_background(app.clone());
    store::change_line::start(app.clone());
    println!("Starbase server {}: {} on :{port}, keeping {} versions", env!("CARGO_PKG_VERSION"), app.store.root.display(), app.store.keep);
    if !auth {
        println!("Sign-in is OFF (STARBASE_AUTH=off): anyone who can reach this port can read and change every file.");
    } else {
        let (said, none) = accounts_said(&app.store);
        println!("{said}");
        if !none {
            into_own_folders(&app.store);
        }
    }
    // The photo index starts now (its first rescan runs in the background); pictures are read in
    // child processes of this program, each with limits of its own.
    match std::env::current_exe() {
        Ok(exe) => photos::use_child_processes(exe),
        Err(e) => eprintln!("Photos: pictures are read in this process ({e})"),
    }
    if let Some(p) = photos::service(&app.store) {
        if p.cache_dir().starts_with(&app.store.root) {
            println!(
                "Photos: index and thumbnails in {} (inside the storage folder; set STARBASE_PHOTOS_CACHE or mount a volume at /cache to keep them on a local disk).",
                p.cache_dir().display()
            );
        } else {
            println!("Photos: index and thumbnails in {}.", p.cache_dir().display());
        }
        println!("Photos: {} workers, {} MB each.", p.cfg.workers, p.cfg.child_memory / 1024 / 1024);
    }
    if auth {
        // Card 702: said in the log only; a slow or silent disk holds up nothing.
        let app = app.clone();
        std::thread::spawn(move || {
            for line in start_check::people(&app.store).into_iter().chain(spaces::left_behind(&app.store, &crate::photolink::own_folders(&app.store)))
            {
                println!("{line}");
            }
        });
    }
    start_change_source(&app.store);
    tokio::spawn(backup_schedule(app.clone()));
    if auth {
        tokio::spawn(updatecheck::schedule(app.clone()));
    }
    tokio::spawn(bin_purge_schedule(app.clone()));
    // Card 193 (review 1 L7): once a day, uploads in pieces nobody carried on for a day go (the
    // records under the store lock; the walk for part files left in moved folders without it).
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(24 * 60 * 60)).await;
                let a = app.clone();
                let _ = crate::lockstat::spawn_blocking(move || {
                    let n = {
                        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                        a.store.sweep_upload_records()
                    };
                    let m = a.store.sweep_orphan_parts();
                    if n + m > 0 {
                        log::note(&a.store, &format!("uploads: removed {n} unfinished upload(s) and {m} left-over part file(s)"));
                    }
                })
                .await;
            }
        });
    }
    // Card 311: once an hour, notebooks that have been in a Notes Bin for 30 days go for good.
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60 * 60)).await;
                let a = app.clone();
                let _ = crate::lockstat::spawn_blocking(move || {
                    let (n, k) = {
                        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                        notes::purge_all(&a.store)
                    };
                    if n + k > 0 {
                        log::note(&a.store, &format!("notes bin: {n} notebook(s) and {k} note(s) deleted after 30 days"));
                    }
                    // Card 148 step 2f: Kanban cards in a board's Bin for 30 days go too.
                    let c = {
                        let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                        kanbanbin::purge_boards(&a.store, store::now() as i64)
                    };
                    if c > 0 {
                        log::note(&a.store, &format!("kanban bin: {c} card(s) deleted after 30 days"));
                    }
                })
                .await;
            }
        });
    }
    // Card 276: journal lines older than a minute go into their files (bounds what an older
    // version put back after a crash could miss).
    {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                let a = app.clone();
                if let Ok(Err(e)) = crate::lockstat::spawn_blocking(move || a.store.fold_if_due(store::FOLD_AGE)).await {
                    eprintln!("Could not fold the journals: {e}");
                }
            }
        });
    }
    let at_stop = app.clone();
    let router = router(app);
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Can't listen on port {port}: {e}");
            std::process::exit(1);
        }
    };
    // Card 419: at a stop every open spreadsheet saves what it has unsaved (live_stop.rs).
    let (halt, halted) = tokio::sync::oneshot::channel::<()>();
    let serving = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async {
        let _ = halted.await;
    });
    live::stop::serve_until(at_stop.clone(), serving.into_future(), halt, shutdown()).await;
    // Card 276: a clean stop leaves every file as an older version reads it (no journal beside it).
    let _g = store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _c = spaces::CHANGED_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Err(e) = at_stop.store.fold_journals_at_stop() {
        eprintln!("Could not fold the journals: {e}");
    }
}

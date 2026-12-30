//! Live lines (the WebSockets of live.rs, folderlive.rs and here.rs) follow the sign-in they were opened with:
//! a line stands as long as its sign-in does. Every line of a browser session is listed here under
//! that session's hash (never the token):
//!
//! - a sign-in that is ended (auth.rs `end_*`) tells its lines before the request that ended it is
//!   answered. From then on a room takes nothing more from them, and they close;
//! - one that runs out, or goes from the list in another way, is found by a look at the list: one
//!   look for all lines of the server together, every [`RECHECK`]. A look that fails says nothing
//!   about anybody: the lines stay and are looked at again.
//!
//! The page is never told "no access" for this: it would throw away what it has not sent. The line
//! just closes; the page tries again, finds that it has to sign in, and sends what waited afterwards.
//! Desktop apps (devices.rs) and servers without sign-in have no session: nothing here is theirs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use axum::http::HeaderMap;
use axum::response::{IntoResponse as _, Response};
use tokio::sync::watch;

use crate::store::Store;
use crate::{Shared, auth};

/// How often the list of sign-ins is looked at while lines are open.
#[cfg(not(test))]
const RECHECK: Duration = Duration::from_secs(30);
#[cfg(test)]
pub(crate) const RECHECK: Duration = Duration::from_millis(300);
/// How often a line asks whether that look is due (this reads nothing).
const DUE: Duration = Duration::from_millis(RECHECK.as_millis() as u64 / 6);
/// The code a line is closed with when its sign-in is over.
pub(crate) const SIGN_IN_OVER: u16 = 4003;
/// How long the page may take to hear that.
const GOODBYE: Duration = Duration::from_secs(3);

/// Who opens a live line, and what ends it. The door of all of them: live.rs, folderlive.rs, here.rs.
pub struct Caller {
    /// `None`: sign-in is off.
    pub user: Option<auth::User>,
    /// The hash of the token of a desktop app (devices.rs): its lines end as soon as that device is removed.
    pub device: Option<String>,
    /// Moves on when any device was removed.
    pub revoked: watch::Receiver<u64>,
    /// The sign-in of a browser session.
    pub line: Option<Arc<Line>>,
}

/// Who asks for a live line; signed out: the refusal.
pub fn caller(app: &Shared, headers: &HeaderMap) -> Result<Caller, Response> {
    // Listening for removed devices before the sign-in is checked: a device removed in between
    // is caught either way (refused here, or seen as a change at once). The same for the sign-in itself.
    let revoked = crate::devices::REVOKED.subscribe();
    let line = crate::session_line(app, headers);
    // Card 334 slice 3: who is asking, worked out once (was twice: the check, then the person).
    let user = crate::current_user(app, headers);
    if app.auth && user.is_none() {
        return Err(crate::please_sign_in(app, headers).into_response());
    }
    let device = crate::guard::device_token(headers).filter(|_| app.auth).map(|t| crate::devices::hash(&t));
    Ok(Caller { user, device, revoked, line })
}

/// The open lines of one server (one storage folder).
struct Open {
    /// By the hash of the session they were opened with.
    lines: HashMap<String, Vec<Weak<Line>>>,
    looked: Instant,
    looking: bool,
}

static OPEN: LazyLock<Mutex<HashMap<PathBuf, Open>>> = LazyLock::new(Mutex::default);

fn all() -> MutexGuard<'static, HashMap<PathBuf, Open>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// One open line and whether its sign-in is over.
pub struct Line {
    root: PathBuf,
    session: String,
    over: watch::Sender<bool>,
}

impl Line {
    /// Lists a line opened with the session `token`. Call it BEFORE looking who that is: a sign-in
    /// that ends in between is then seen by one of the two.
    pub fn open(store: &Store, token: &str) -> Arc<Line> {
        let line = Arc::new(Line { root: store.root.clone(), session: auth::token_hash(token), over: watch::Sender::new(false) });
        let mut all = all();
        let open = all.entry(line.root.clone()).or_insert_with(|| Open { lines: HashMap::new(), looked: Instant::now(), looking: false });
        open.lines.entry(line.session.clone()).or_default().push(Arc::downgrade(&line));
        line
    }

    pub fn is_over(&self) -> bool {
        *self.over.borrow()
    }

    fn end(&self) {
        self.over.send_replace(true);
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        let mut all = all();
        let Some(open) = all.get_mut(&self.root) else { return };
        if let Some(of) = open.lines.get_mut(&self.session) {
            of.retain(|l| l.strong_count() > 0);
            if of.is_empty() {
                open.lines.remove(&self.session);
            }
        }
        if open.lines.is_empty() && !open.looking {
            all.remove(&self.root);
        }
    }
}

/// The open lines of the server at `root` whose session `which` picks. (A `Line` must not be dropped
/// while the list is locked: its drop locks it.)
fn lines(root: &Path, which: impl Fn(&str) -> bool) -> Vec<Arc<Line>> {
    let all = all();
    let Some(open) = all.get(root) else { return Vec::new() };
    open.lines.iter().filter(|(session, _)| which(session)).flat_map(|(_, of)| of).filter_map(Weak::upgrade).collect()
}

/// The sign-ins with these hashes are over (call it once the list of sign-ins says so).
pub fn end(store: &Store, sessions: &[String]) {
    for line in lines(&store.root, |s| sessions.iter().any(|gone| gone == s)) {
        line.end();
    }
}

/// Whether every open line of the session `token` has been told that its sign-in is over.
#[cfg(test)]
pub(crate) fn all_over(store: &Store, token: &str) -> bool {
    let session = auth::token_hash(token);
    lines(&store.root, |s| s == session).iter().all(|l| l.is_over())
}

/// Looks at the list of sign-ins once, for all open lines of this server.
fn look(store: &Store) {
    // The lines first: one opened after the list was read is not judged by it.
    let open = lines(&store.root, |_| true);
    match auth::sessions_now(store) {
        Ok(now) => open.iter().filter(|l| !now.contains(&l.session)).for_each(|l| l.end()),
        Err(e) => eprintln!("the sign-ins of the open pages can't be checked now ({e}); looked at again."),
    }
}

/// Whether the look is due; whoever is told so makes it ([`Looking`]).
fn due(root: &Path) -> Option<Looking> {
    let mut all = all();
    let open = all.get_mut(root).filter(|o| !o.looking && o.looked.elapsed() >= RECHECK)?;
    (open.looking, open.looked) = (true, Instant::now());
    Some(Looking(root.to_path_buf()))
}

/// A look under way: only one at a time, however long the disk takes.
struct Looking(PathBuf);

impl Drop for Looking {
    fn drop(&mut self) {
        let mut all = all();
        if let Some(open) = all.get_mut(&self.0) {
            open.looking = false;
            if open.lines.is_empty() {
                all.remove(&self.0);
            }
        }
    }
}

/// Returns when the sign-in of `line` is over (never for a line without one), and has the list
/// looked at when that is due.
pub async fn over(app: &Shared, line: Option<&Arc<Line>>) {
    let Some(line) = line else { return std::future::pending().await };
    let mut over = line.over.subscribe();
    let mut tick = tokio::time::interval(DUE);
    loop {
        tokio::select! {
            biased;
            _ = over.wait_for(|over| *over) => return,
            _ = tick.tick() => {
                if let Some(looking) = due(&line.root) {
                    let app = app.clone();
                    // Not waited for: a sign-in that ends while the disk is slow still counts at once.
                    drop(crate::lockstat::spawn_blocking(move || {
                        look(&app.store);
                        drop(looking);
                    }));
                }
            },
        }
    }
}

/// Closes a line whose sign-in is over. What the page still sends is read and dropped: closing with
/// unread data would cut off what is on its way to it.
pub async fn close(socket: &mut WebSocket) {
    let _ = tokio::time::timeout(GOODBYE, async {
        let why = CloseFrame { code: SIGN_IN_OVER, reason: "".into() };
        if socket.send(Message::Close(Some(why))).await.is_ok() {
            while let Some(Ok(_)) = socket.recv().await {}
        }
    })
    .await;
}

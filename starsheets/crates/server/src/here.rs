//! Who else has a file open (card 661), for the apps without a live room: a page of Docs or Slides keeps one
//! WebSocket to `/api/here` for the file it shows.
//!
//! - page -> server: `{"here": 1, "file": id, "page": "<its own random id>", "as": "<whose page it is>"}` once, then
//!   `{"typing": true}` now and then while it holds a change that isn't saved;
//! - server -> page: `{"people": [{"username", "name", "colour", "can", "typing"}]}`: everybody else, each person once,
//!   by name, whenever that changes; `{"beat": 1}` now and then, so that the page notices a line that died;
//! - and before it closes for good: `{"no_access": true}` (the same for a file that isn't there), `{"other_person":
//!   true}` or `{"old": true}`.
//!
//! Who may hear it: a signed-in person who may open the file, judged when they come, every [`LOOK`], and at once when
//! sharing changes ([`Files::recheck`]): from that moment nothing is sent to anybody until all are judged again, and
//! who lost it is told so and nothing more. A visitor with a public link has no line, and is told to nobody.
//! What it costs: one small task per open page, and one look for all pages of the server together, only while there
//! are any. The store's lock is held only to work out roles; no disk is waited for under it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::auth::User;
use crate::sharing::{Access, Role};
use crate::store::failed_reads;
use crate::{App, Shared, lines};

/// The version of the messages above.
const VERSION: u64 = 1;
/// How often everybody's access is judged again, and whether their files are still there.
const LOOK: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(30) };
/// How often it is seen to whether anything is due (this reads nothing).
const TICK: Duration = if cfg!(test) { Duration::from_millis(100) } else { Duration::from_secs(5) };
/// Somebody counts as typing this long after their page last said so (a page says it again well before).
const TYPING: Duration = if cfg!(test) { Duration::from_secs(3) } else { Duration::from_secs(60) };
const BEAT: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(30) };
/// A page that said nothing this long, not even the answer to a ping, is gone (a closed laptop).
const SILENT: Duration = if cfg!(test) { Duration::from_secs(8) } else { Duration::from_secs(75) };
/// How long a page may take to say which file, and to take one message.
const PATIENCE: Duration = Duration::from_secs(10);
/// The longest message a page may send, and the longest id of its own.
const MAX_MESSAGE: usize = 4096;
const MAX_PAGE: usize = 64;

/// What a page is to be told next. Only the newest counts: a slow page never has a queue.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Nothing,
    People(String),
    NoAccess,
    /// The same page came back on another connection.
    Replaced,
}

/// One open page.
struct Seat {
    n: u64,
    page: String,
    /// `None`: sign-in is off, then `name` is "Guest 1".
    user: Option<User>,
    name: String,
    role: Role,
    /// False: access may have changed and their role can't be read. Told nothing and told to nobody until it can.
    known: bool,
    typing: Option<Instant>,
    out: watch::Sender<Told>,
}

impl Seat {
    fn is_person(&self, user: Option<&User>, name: &str) -> bool {
        match (&self.user, user) {
            (Some(a), Some(b)) => a.username == b.username,
            (None, None) => self.name == name,
            _ => false,
        }
    }

    fn typing(&self) -> bool {
        self.typing.is_some_and(|at| at.elapsed() < TYPING)
    }
}

#[derive(Default)]
struct OpenFile {
    seats: Vec<Seat>,
    guests: u32,
}

impl OpenFile {
    /// Everybody here, each person once, by name: what they are (for [`Seat::is_person`]) and what is said of them.
    fn people(&self) -> Vec<(Option<User>, String, Value)> {
        let mut by_name: BTreeMap<(String, String), (&Seat, Role, bool)> = BTreeMap::new();
        for s in self.seats.iter().filter(|s| s.known) {
            let username = s.user.as_ref().map_or(&s.name, |u| &u.username);
            let e = by_name.entry((s.name.to_lowercase(), username.clone())).or_insert((s, Role::None, false));
            (e.1, e.2) = (e.1.max(s.role), e.2 || s.typing());
        }
        let said = |(s, role, typing): (&Seat, Role, bool)| {
            let can = match role {
                Role::Owner | Role::Edit => "edit",
                Role::Comment => "comment",
                Role::View | Role::None => "view",
            };
            let (username, colour) = match &s.user {
                Some(u) => (u.username.clone(), u.colour.clone()),
                None => (String::new(), starbase_design::people::css(starbase_design::people::person_colour(&s.name))),
            };
            (s.user.clone(), s.name.clone(), json!({"username": username, "name": s.name, "colour": colour, "can": can, "typing": typing}))
        };
        by_name.into_values().map(said).collect()
    }

    /// Tells every page who else is here (a page that has just that already isn't sent it again).
    fn tell(&self) {
        let people = self.people();
        for s in self.seats.iter().filter(|s| s.known) {
            let others: Vec<&Value> = people.iter().filter(|(u, name, _)| !s.is_person(u.as_ref(), name)).map(|(_, _, v)| v).collect();
            s.out.send_replace(Told::People(json!({ "people": others }).to_string()));
        }
    }
}

#[derive(Default)]
struct Inner {
    files: HashMap<String, OpenFile>,
    /// The `asked` everybody here was last judged for.
    judged: u64,
    /// A task looks after the pages.
    looking: bool,
}

/// Every file somebody has open, on this server.
#[derive(Default)]
pub struct Files {
    inner: Mutex<Inner>,
    /// Moves on whenever access may have changed.
    asked: AtomicU64,
    wake: Notify,
    next: AtomicU64,
    /// A look at whether the files are there is under way (a hung share: for long).
    checking: AtomicBool,
}

impl Files {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Access may have changed: nobody is told anything until everybody is judged again, which starts now.
    pub fn recheck(&self) {
        self.asked.fetch_add(1, SeqCst);
        self.wake.notify_one();
    }

    /// Whether nothing may be sent now.
    fn held(&self, inner: &Inner) -> bool {
        self.asked.load(SeqCst) != inner.judged
    }

    fn tell(&self, inner: &Inner, file: &str) {
        if let Some(f) = inner.files.get(file).filter(|_| !self.held(inner)) {
            f.tell();
        }
    }

    /// Takes a page in whose role was worked out after `asked` was read. `None`: access may have changed since.
    fn sit(app: &Shared, asked: u64, file: &str, page: &str, user: Option<User>, role: Role) -> Option<(Sitting, watch::Receiver<Told>)> {
        let here = &app.rooms.here;
        let mut guard = here.inner();
        let inner = &mut *guard;
        if here.asked.load(SeqCst) != asked {
            return None;
        }
        if inner.files.is_empty() {
            inner.judged = asked;
        }
        let f = inner.files.entry(file.to_string()).or_default();
        // The same page back on another connection: that one is over, and a guest keeps their name.
        let same = |s: &Seat| s.page == page && s.user.as_ref().map(|u| &u.username) == user.as_ref().map(|u| &u.username);
        let old = f.seats.iter().position(same).map(|i| f.seats.remove(i));
        if let Some(old) = &old {
            old.out.send_replace(Told::Replaced);
        }
        let name = match (&user, &old) {
            (Some(u), _) => u.name.clone(),
            (None, Some(old)) => old.name.clone(),
            (None, None) => {
                f.guests += 1;
                format!("Guest {}", f.guests)
            }
        };
        let n = here.next.fetch_add(1, SeqCst);
        let (out, rx) = watch::channel(Told::Nothing);
        let typing = old.and_then(|o| o.typing).filter(|_| role >= Role::Edit);
        f.seats.push(Seat { n, page: page.to_string(), user, name, role, known: true, typing, out });
        here.tell(inner, file);
        if !std::mem::replace(&mut inner.looking, true) {
            tokio::spawn(look_after(app.clone()));
        }
        Some((Sitting { app: app.clone(), file: file.to_string(), n }, rx))
    }

    fn typing(&self, file: &str, n: u64) {
        let mut inner = self.inner();
        let Some(s) = inner.files.get_mut(file).and_then(|f| f.seats.iter_mut().find(|s| s.n == n)) else { return };
        if s.role < Role::Edit {
            return;
        }
        let was = s.typing();
        s.typing = Some(Instant::now());
        if !was {
            self.tell(&inner, file);
        }
    }

    /// Forgets who stopped typing.
    fn forget_typing(&self) {
        let mut inner = self.inner();
        let mut changed = Vec::new();
        for (file, f) in &mut inner.files {
            for s in f.seats.iter_mut().filter(|s| s.typing.is_some() && !s.typing()) {
                s.typing = None;
                changed.push(file.clone());
            }
        }
        changed.dedup();
        changed.iter().for_each(|file| self.tell(&inner, file));
    }

    /// Everybody here, with the files they have open.
    fn who(&self) -> HashMap<Option<String>, HashSet<String>> {
        let mut who: HashMap<_, HashSet<String>> = HashMap::new();
        for (file, f) in &self.inner().files {
            for s in &f.seats {
                who.entry(s.user.as_ref().map(|u| u.username.clone())).or_default().insert(file.clone());
            }
        }
        who
    }

    /// Judges everybody again. False: somebody's role couldn't be read, look again soon.
    fn look(&self, app: &App) -> bool {
        let asked = self.asked.load(SeqCst);
        // (Username, file) -> who they are now, and their role (`None`: it couldn't be read).
        let mut now = HashMap::new();
        // Their names and colours as they are now; an account that is gone may nothing.
        let (users, unread) = reads(|| crate::auth::users(&app.store));
        for (who, files) in self.who() {
            let user = users.iter().find(|u| Some(&u.username) == who.as_ref()).cloned();
            let gone = who.is_some() && user.is_none();
            let files: Vec<String> = files.into_iter().collect();
            let roles = if gone { vec![(!unread).then_some(Role::None); files.len()] } else { roles(app, user.as_ref(), &files) };
            for (file, role) in files.into_iter().zip(roles) {
                now.insert((who.clone(), file), (user.clone(), role));
            }
        }
        let mut guard = self.inner();
        let inner = &mut *guard;
        if self.asked.load(SeqCst) != asked {
            // Judged by what was so before the newest change: once more, and nothing is sent until then.
            return false;
        }
        let news = asked != inner.judged;
        let mut all_known = true;
        for (file, f) in &mut inner.files {
            f.seats.retain_mut(|s| {
                // (Not in the list: they came meanwhile, judged since that change.)
                let key = (s.user.as_ref().map(|u| u.username.clone()), file.clone());
                match now.get(&key) {
                    None => {}
                    Some((_, None)) => {
                        s.known &= !news;
                        if !s.known {
                            // Nor what was waiting to be sent from before the change.
                            s.out.send_replace(Told::Nothing);
                        }
                        all_known = false;
                    }
                    Some((_, Some(Role::None))) => {
                        s.out.send_replace(Told::NoAccess);
                        return false;
                    }
                    Some((user, Some(role))) => {
                        (s.role, s.known) = (*role, true);
                        if let Some(u) = user {
                            (s.name, s.user) = (u.name.clone(), Some(u.clone()));
                        }
                        if *role < Role::Edit {
                            s.typing = None;
                        }
                    }
                }
                true
            });
        }
        inner.files.retain(|_, f| !f.seats.is_empty());
        inner.judged = asked;
        inner.files.values().for_each(OpenFile::tell);
        all_known
    }

    /// Ends the lines of the files that are gone from the disk without Starbase knowing (taken away by hand). Waits
    /// for the disk, so never under a lock; a share that hangs says nothing about its files.
    fn check_places(&self, app: &App) {
        let files: Vec<String> = self.inner().files.keys().cloned().collect();
        let index = app.store.index();
        for file in files {
            let Some(path) = index.get(&file).filter(|p| app.store.gone_from_disk(p)) else { continue };
            if app.store.index().get(&file) == Some(path)
                && let Some(f) = self.inner().files.remove(&file)
            {
                f.seats.iter().for_each(|s| drop(s.out.send_replace(Told::NoAccess)));
            }
        }
    }
}

/// `read`, and whether something it needed could not be read.
fn reads<T>(read: impl FnOnce() -> T) -> (T, bool) {
    let before = failed_reads::count_here_but_locks();
    let got = read();
    (got, before != failed_reads::count_here_but_locks())
}

/// What `user` may do with each of `files`, by the rule of a live room (`live::role_in`), at the places the list of
/// files has them: nothing is looked up on the disk. `None`: a record couldn't be read, so nobody can tell.
fn roles(app: &App, user: Option<&User>, files: &[String]) -> Vec<Option<Role>> {
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    let ((index, access), unread) = reads(|| (app.store.index(), Access::new(&app.store, app.auth, user)));
    let role = |file: &String| {
        // A made-up id is nobody's (a view gives the server's owner every id it doesn't know).
        let Some(path) = index.get(file) else { return (!unread).then_some(Role::None) };
        let (role, failed) = reads(|| crate::live::role_in(app, &access, user, file, Some(path.clone())));
        (!unread && !failed).then_some(role)
    };
    files.iter().map(role).collect()
}

/// A page's place; it is free again when the connection goes, whichever way.
struct Sitting {
    app: Shared,
    file: String,
    n: u64,
}

impl Drop for Sitting {
    fn drop(&mut self) {
        let here = &self.app.rooms.here;
        let mut inner = here.inner();
        let Some(f) = inner.files.get_mut(&self.file) else { return };
        let before = f.seats.len();
        f.seats.retain(|s| s.n != self.n);
        if f.seats.len() == before {
            return;
        }
        if f.seats.is_empty() {
            inner.files.remove(&self.file);
        } else {
            here.tell(&inner, &self.file);
        }
    }
}

/// Looks after the open pages of this server while there are any.
async fn look_after(app: Shared) {
    let here = &app.rooms.here;
    let (mut looked, mut sure) = (Instant::now(), true);
    loop {
        tokio::select! {
            () = here.wake.notified() => {}
            () = tokio::time::sleep(TICK) => {}
        }
        {
            let mut inner = here.inner();
            if inner.files.is_empty() {
                inner.looking = false;
                return;
            }
        }
        here.forget_typing();
        let due = looked.elapsed() >= LOOK;
        let news = here.held(&here.inner());
        if !due && !news && sure {
            continue;
        }
        let a = app.clone();
        sure = crate::lockstat::spawn_blocking(move || a.rooms.here.look(&a)).await.unwrap_or(false);
        if due {
            looked = Instant::now();
            if !here.checking.swap(true, SeqCst) {
                let a = app.clone();
                // Not waited for: a share that hangs holds up nobody's access.
                drop(crate::lockstat::spawn_blocking(move || {
                    a.rooms.here.check_places(&a);
                    a.rooms.here.checking.store(false, SeqCst);
                }));
            }
        }
    }
}

// ---------------------------------------------------------------- one page's connection

pub async fn ws(State(app): State<Shared>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    let caller = match lines::caller(&app, &headers) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    upgrade.max_message_size(MAX_MESSAGE).max_frame_size(MAX_MESSAGE).on_upgrade(move |mut socket| async move {
        let line = caller.line.clone();
        tokio::select! {
            biased;
            () = lines::over(&app, line.as_ref()) => lines::close(&mut socket).await,
            () = connection(&app, &mut socket, caller) => {}
        }
    })
}

/// False: the page is gone, or takes nothing.
async fn say(socket: &mut WebSocket, text: String) -> bool {
    matches!(tokio::time::timeout(PATIENCE, socket.send(Message::Text(text.into()))).await, Ok(Ok(())))
}

/// The first message, if it is one of ours.
async fn hello(socket: &mut WebSocket) -> Option<Value> {
    loop {
        match tokio::time::timeout(PATIENCE, socket.recv()).await.ok()?? {
            Ok(Message::Text(t)) => return serde_json::from_str(&t).ok(),
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
            _ => return None,
        }
    }
}

async fn connection(app: &Shared, socket: &mut WebSocket, caller: lines::Caller) {
    let lines::Caller { user, device, mut revoked, line } = caller;
    let Some(hello) = hello(socket).await else { return };
    let of = |key: &str| hello.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let (file, page) = (of("file"), of("page"));
    if hello.get("here").and_then(Value::as_u64) != Some(VERSION) {
        say(socket, json!({"old": true}).to_string()).await;
        return;
    }
    // Card 424: a page loaded for somebody else is not here as the person signed in now.
    if user.as_ref().is_some_and(|me| me.username != of("as")) {
        say(socket, json!({"other_person": true}).to_string()).await;
        return;
    }
    if page.is_empty() || page.len() > MAX_PAGE {
        return;
    }
    // Judged again if access may have changed meanwhile. When nobody can tell, the line just ends: the page tries again.
    let (sitting, mut told) = loop {
        let asked = app.rooms.here.asked.load(SeqCst);
        let (a, u, f) = (app.clone(), user.clone(), file.clone());
        let judged = crate::lockstat::spawn_blocking(move || roles(&a, u.as_ref(), &[f]).pop().flatten()).await;
        let Ok(Some(role)) = judged else { return };
        if role == Role::None {
            say(socket, json!({"no_access": true}).to_string()).await;
            return;
        }
        if let Some(seat) = Files::sit(app, asked, &file, &page, user.clone(), role) {
            break seat;
        }
    };
    let here = &app.rooms.here;
    let mut beat = tokio::time::interval(BEAT);
    beat.tick().await;
    let (mut heard, mut last) = (Instant::now(), String::new());
    loop {
        let mut out = None;
        tokio::select! {
            gone = revoked.changed(), if device.is_some() => {
                if gone.is_err() || !crate::devices::is_live(&app.store, device.as_deref().unwrap_or_default()) {
                    return;
                }
            },
            news = told.changed() => {
                if news.is_err() {
                    return;
                }
                let news = told.borrow_and_update().clone();
                match news {
                    // (Said again once everybody is judged: `look` tells all.)
                    Told::People(p) if p != last && !here.held(&here.inner()) => {
                        last.clone_from(&p);
                        out = Some(p);
                    }
                    Told::Nothing | Told::People(_) => {}
                    Told::NoAccess => {
                        say(socket, json!({"no_access": true}).to_string()).await;
                        return;
                    }
                    Told::Replaced => return,
                }
            },
            _ = beat.tick() => {
                if heard.elapsed() >= SILENT || !matches!(tokio::time::timeout(PATIENCE, socket.send(Message::Ping(Vec::new().into()))).await, Ok(Ok(()))) {
                    return;
                }
                out = Some(json!({"beat": 1}).to_string());
            },
            incoming = socket.recv() => {
                heard = Instant::now();
                match incoming {
                    Some(Ok(Message::Text(t))) => {
                        if serde_json::from_str::<Value>(&t).is_ok_and(|v| v["typing"] == json!(true)) {
                            here.typing(&file, sitting.n);
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                    Some(Ok(_)) => {}
                }
            },
        }
        // Nothing more once the sign-in is over (its caller closes the line).
        if line.as_ref().is_some_and(|l| l.is_over()) {
            return std::future::pending().await;
        }
        if let Some(text) = out
            && !say(socket, text).await
        {
            return;
        }
    }
}

//! People (owner, card 694): the windows that remove somebody and that put away what is still kept
//! under a name without an account. It draws, and says what to ask the server; `account/mod.rs`
//! (browser only) asks it. The sentences are in `removal_words.rs`.
//!
//! What People and the names that wait say afterwards decides how a removal ended, never the text
//! of an error: an answer can be lost, and an error can come when the account is gone already.

use egui::{RichText, Ui};
use serde_json::Value as Json;
use starbase_design::people::user_hint;
use starbase_design::ui::{Confirm, Question};

use crate::account_removal_words::{self as words, Line, Preview, Report, Said, shown};
use crate::{house, theme};

/// How long the page waits: a removal moves files, a look doesn't.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) const LOOK_MS: i32 = 30_000;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) const REMOVE_MS: i32 = 120_000;

const WIDTH: f32 = 460.0;
/// How many of a long list show at first.
const FEW: usize = 3;
/// What stands above and below the scrolling lines of the question: title, sentences, switch, buttons, margins.
const AROUND: f32 = 400.0;

/// What to ask the server.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ask {
    /// What removing this username would do.
    Look(String),
    Remove {
        username: String,
        id: String,
        /// Their public links stop working.
        end: bool,
    },
    /// Everybody who has an account.
    People,
    /// The names that wait to be put away.
    Waiting,
    PutAway(String),
    /// Read the list behind the window again; no answer comes here.
    Refresh,
    /// Show this folder in Drive.
    Open(String),
}

/// A question to the server. The answer comes back with its number.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Request {
    pub number: u64,
    pub ask: Ask,
}

/// The server's answer: its status and what it said. None: it didn't come.
pub(crate) type Answer = Option<(u16, Json)>;

/// Somebody in the list of People.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Somebody {
    pub username: String,
    pub name: String,
    /// The account, whatever its username is called ("" when the server didn't say).
    pub id: String,
}

/// What is read again after a removal that didn't say it was done.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Read {
    /// Whether the account is still there.
    People,
    /// It is: whether trying again can help.
    Why,
    /// It isn't: whether something is still kept under its name.
    Waiting,
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// What they have is looked up.
    Looking,
    /// The question, and whether their public links stop too.
    Asking(Preview, bool),
    /// The choice about their public links, when there are any.
    Removing(Option<bool>),
    /// Finding out how it ended. The text: what the server said against it; None: no answer came.
    After(Option<String>, Read),
    PutAsking,
    Putting,
    PutAfter(Option<String>),
    End(End),
}

/// The last window: what it says and what can be done.
#[derive(Clone, Debug, PartialEq)]
struct End {
    said: Said,
    then: Then,
}

#[derive(Clone, Debug, PartialEq)]
enum Then {
    Nothing,
    LookAgain,
    PutAway,
    PutAgain,
    Open(String),
}

impl Then {
    fn label(&self) -> Option<&'static str> {
        match self {
            Then::Nothing => None,
            Then::LookAgain | Then::PutAgain => Some("Try again"),
            Then::PutAway => Some("Put away…"),
            Then::Open(_) => Some("Open folder"),
        }
    }
}

/// What was picked in a window.
enum Does {
    /// Ask this; the window waits in this step.
    Ask(Ask, Step),
    /// Look them up again, from the beginning.
    Again(Somebody),
    PutAway(String),
    Open(String),
}

struct Window {
    who: Somebody,
    step: Step,
    /// The number of the question whose answer it waits for.
    waits: u64,
    /// The long lists are open.
    all: bool,
}

#[derive(Default)]
pub(crate) struct Removal {
    /// Counts the questions: an answer to an earlier one, or to an earlier window, changes nothing.
    number: u64,
    window: Option<Window>,
    /// The owner who does it.
    me: String,
    /// Everybody, as People last showed them.
    everyone: Vec<Somebody>,
}

/// What the server said against it.
fn error_of(answer: &Answer) -> Option<String> {
    // A gateway that gave up has no `error`: the server itself may still be at it.
    answer.as_ref().and_then(|(status, v)| v["error"].as_str().filter(|_| *status >= 400)).map(str::to_string)
}

/// The owner's own sign-in ended before anything was done.
fn signed_out(answer: &Answer) -> bool {
    answer.as_ref().is_some_and(|(status, _)| *status == 401)
}

const SIGN_IN: &str = "Your sign-in has ended, so nothing was changed. Close this window and People: Starbase then signs you in again.";

/// The names without an account that something is still kept under; an error: it can't be told.
pub(crate) type Waiting = Result<Vec<String>, ()>;

/// The names that wait, from the server's answer; None: it can't be told.
pub(crate) fn waiting_of(answer: &Answer) -> Option<Vec<String>> {
    let (status, v) = answer.as_ref()?;
    let list = v["folders"].as_array().filter(|_| *status == 200)?;
    list.iter().map(|f| f.as_str().map(str::to_string)).collect()
}

impl Removal {
    /// The list of people as it was read, and who looks at it.
    pub(crate) fn people(&mut self, me: &str, everyone: Vec<Somebody>) {
        (self.me, self.everyone) = (me.to_string(), everyone);
    }

    fn call(&self, username: &str) -> String {
        let name = self.everyone.iter().find(|p| p.username == username).map_or("", |p| p.name.as_str());
        shown(name, username).to_string()
    }

    fn ask(&mut self, ask: Ask) -> Request {
        self.number += 1;
        if let Some(w) = &mut self.window {
            w.waits = self.number;
        }
        Request { number: self.number, ask }
    }

    /// "Remove…" was picked for somebody.
    pub(crate) fn open(&mut self, who: Somebody) -> Request {
        let look = Ask::Look(who.username.clone());
        self.window = Some(Window { who, step: Step::Looking, waits: 0, all: false });
        self.ask(look)
    }

    /// "Put away" was picked for a name without an account.
    pub(crate) fn open_put_away(&mut self, name: &str) {
        let who = Somebody { username: name.to_string(), ..Somebody::default() };
        self.window = Some(Window { who, step: Step::PutAsking, waits: 0, all: false });
    }

    pub(crate) fn close(&mut self) {
        self.window = None;
    }

    fn end(&mut self, said: Said, then: Then) {
        if let Some(w) = &mut self.window {
            (w.step, w.all) = (Step::End(End { said, then }), false);
        }
    }

    fn refresh() -> Vec<Request> {
        vec![Request { number: 0, ask: Ask::Refresh }]
    }

    /// The server answered question `number`. Returns what to ask next.
    pub(crate) fn answered(&mut self, number: u64, answer: Answer) -> Vec<Request> {
        let Some(w) = self.window.as_mut().filter(|w| w.waits == number) else {
            // Its window was closed; what it did shows in the list.
            return Self::refresh();
        };
        w.waits = 0;
        let who = shown(&w.who.name, &w.who.username).to_string();
        let username = w.who.username.clone();
        match w.step.clone() {
            Step::Looking => {
                let preview = answer.as_ref().filter(|(status, _)| *status == 200).and_then(|(_, v)| Preview::read(v));
                match preview {
                    Some(p) if !w.who.id.is_empty() && p.id != w.who.id => self.end(words::nobody(&who, &username), Then::Nothing),
                    Some(p) => {
                        (w.who.name, w.who.id) = (p.name.clone(), p.id.clone());
                        match p.why.clone() {
                            Some(why) => self.end(words::cant(shown(&p.name, &p.username), &why), Then::Nothing),
                            // Every time the switch is off at first.
                            None => w.step = Step::Asking(p, false),
                        }
                        return Vec::new();
                    }
                    None if answer.as_ref().is_some_and(|(status, _)| *status == 404) => self.end(words::nobody(&who, &username), Then::Nothing),
                    None => {
                        let said = match error_of(&answer) {
                            Some(e) => (format!("Remove {who}?"), vec![Line::Text(e)]),
                            None => ("No answer from the server".to_string(), vec![Line::Text("Nothing was changed.".into())]),
                        };
                        self.end(said, Then::LookAgain);
                        return Vec::new();
                    }
                }
                Self::refresh()
            }
            Step::Removing(ended) => {
                if let Some(report) = answer.as_ref().filter(|(status, _)| *status == 200).and_then(|(_, v)| Report::read(v)) {
                    let lines = report.removed(&who, &self.me, ended, &|u| self.call(u));
                    let then = report.folder.map_or(Then::Nothing, Then::Open);
                    self.end((format!("{who} is removed"), lines), then);
                    return Self::refresh();
                }
                if signed_out(&answer) {
                    self.end(words::still_there(&who, SIGN_IN, false), Then::Nothing);
                    return Vec::new();
                }
                w.step = Step::After(error_of(&answer), Read::People);
                vec![self.ask(Ask::People)]
            }
            Step::After(refused, Read::People) => match self.is_there(&answer) {
                Some(true) if refused.is_some() => self.read(refused, Read::Why, Ask::Look(username)),
                // The first request may still be at work.
                Some(true) => self.finish(words::no_answer(&who), Then::Nothing),
                Some(false) => self.read(refused, Read::Waiting, Ask::Waiting),
                None => self.finish(words::maybe(&who, refused.as_deref()), Then::Nothing),
            },
            // Gone in the meantime.
            Step::After(refused, Read::Why) if answer.as_ref().is_some_and(|(status, _)| *status == 404) => {
                self.read(refused, Read::Waiting, Ask::Waiting)
            }
            Step::After(refused, Read::Why) => {
                let why = refused.unwrap_or_default();
                let again = answer
                    .as_ref()
                    .filter(|(status, _)| *status == 200)
                    .and_then(|(_, v)| Preview::read(v))
                    .is_some_and(|p| p.why.is_none() && p.id == w.who.id);
                self.finish(words::still_there(&who, &why, again), Then::LookAgain)
            }
            Step::After(refused, Read::Waiting) => match waiting_of(&answer) {
                Some(names) if names.contains(&username) => self.finish(words::half(&who, refused.as_deref()), Then::PutAway),
                Some(_) => self.finish(words::nobody(&who, &username), Then::Nothing),
                None => self.finish(words::maybe(&who, refused.as_deref()), Then::Nothing),
            },
            Step::Putting => {
                if let Some(report) = answer.as_ref().filter(|(status, _)| *status == 200).and_then(|(_, v)| Report::read(v)) {
                    let lines = report.put_away(&self.me, &|u| self.call(u));
                    let then = report.folder.map_or(Then::Nothing, Then::Open);
                    return self.finish((format!("“{username}” is put away"), lines), then);
                }
                if signed_out(&answer) {
                    return self.finish(words::not_yet(SIGN_IN), Then::Nothing);
                }
                w.step = Step::PutAfter(error_of(&answer));
                vec![self.ask(Ask::Waiting)]
            }
            Step::PutAfter(refused) => match (waiting_of(&answer), refused) {
                (Some(names), _) if !names.contains(&username) => self.finish(words::put_already(&username), Then::Nothing),
                (_, Some(why)) => self.finish(words::not_yet(&why), Then::PutAgain),
                (_, None) => self.finish(words::put_no_answer(&username), Then::Nothing),
            },
            Step::Asking(..) | Step::PutAsking | Step::End(_) => Vec::new(),
        }
    }

    fn read(&mut self, refused: Option<String>, read: Read, ask: Ask) -> Vec<Request> {
        if let Some(w) = &mut self.window {
            w.step = Step::After(refused, read);
        }
        vec![self.ask(ask)]
    }

    /// The last window, and the list behind it again.
    fn finish(&mut self, said: Said, then: Then) -> Vec<Request> {
        self.end(said, then);
        Self::refresh()
    }

    /// Whether the account of the window is still there; None: it can't be told. A list without the
    /// owner who asks isn't the list.
    fn is_there(&self, answer: &Answer) -> Option<bool> {
        let list = answer.as_ref().filter(|(status, _)| *status == 200)?.1.as_array()?;
        if !list.iter().any(|p| p["username"].as_str() == Some(&self.me)) {
            return None;
        }
        let who = &self.window.as_ref()?.who;
        Some(list.iter().any(|p| match p["id"].as_str().filter(|id| !id.is_empty() && !who.id.is_empty()) {
            Some(id) => id == who.id,
            None => p["username"].as_str() == Some(&who.username),
        }))
    }

    /// Draws the window when one is open; what to ask the server.
    pub(crate) fn ui(&mut self, ctx: &egui::Context) -> Vec<Request> {
        let Some(mut w) = self.window.take() else { return Vec::new() };
        let (does, close) = self.draw(ctx, &mut w);
        if close {
            return Vec::new();
        }
        self.window = Some(w);
        match does {
            Some(Does::Ask(ask, step)) => {
                if let Some(w) = &mut self.window {
                    w.step = step;
                }
                vec![self.ask(ask)]
            }
            Some(Does::Again(who)) => vec![self.open(who)],
            Some(Does::PutAway(name)) => {
                self.open_put_away(&name);
                Vec::new()
            }
            Some(Does::Open(folder)) => {
                self.close();
                vec![Request { number: 0, ask: Ask::Open(folder) }]
            }
            None => Vec::new(),
        }
    }

    /// Draws the window: what was picked, and whether it closes.
    fn draw(&self, ctx: &egui::Context, w: &mut Window) -> (Option<Does>, bool) {
        let username = w.who.username.clone();
        let who = shown(&w.who.name, &username).to_string();
        // Two people with one name: the title says which.
        let names = starbase_design::people::SameNames::of_people(self.everyone.iter().map(|p| (p.name.as_str(), p.username.as_str())));
        let title = if names.username_shown(&w.who.name, &username, "") { format!("Remove {who} ({username})?") } else { format!("Remove {who}?") };
        let hover = user_hint(&username);
        let first = words::first_lines(&who);
        let question = Question { hover: &hover, width: WIDTH, ..Question::new(&title, &first, "Remove") };
        let locked = |ui: &mut Ui| {
            ui.add_space(house::M);
            let bold = starbase_design::header::bold(ui.ctx(), house::BODY);
            ui.add(starbase_design::ui::copyable(RichText::new(words::locked(&who)).font(bold).color(theme::text())));
        };
        match &mut w.step {
            Step::Looking => {
                let answer = house::confirm_with(ctx, "people:remove", &Question { ready: false, ..question }, |ui| {
                    locked(ui);
                    ui.add_space(house::M);
                    house::note(ui, &format!("Looking up what {who} has…"));
                });
                return (None, answer == Confirm::Cancel);
            }
            Step::Asking(p, end) => {
                let room = (ctx.content_rect().height() - AROUND).max(120.0);
                let answer = house::confirm_with(ctx, "people:remove", &question, |ui| {
                    locked(ui);
                    lines(ui, room, &p.lines(&self.me, *end), &mut w.all);
                    if let Some((label, hint)) = p.switch() {
                        ui.add_space(house::L);
                        house::switch_row(ui, "people:remove:links", &label, &hint, end, true);
                    }
                });
                match answer {
                    Confirm::Open => {}
                    Confirm::Cancel => return (None, true),
                    Confirm::Yes => {
                        let ask = Ask::Remove { username, id: p.id.clone(), end: *end };
                        return (Some(Does::Ask(ask, Step::Removing(p.any_link().then_some(*end)))), false);
                    }
                }
            }
            Step::Removing(_) | Step::After(..) => wait(ctx, &format!("Removing {who}…")),
            Step::Putting | Step::PutAfter(_) => wait(ctx, &format!("Putting “{username}” away…")),
            Step::PutAsking => {
                let (title, line) = (format!("Put away “{username}”?"), words::put_away_does(&username));
                match house::confirm_with(ctx, "people:put-away", &Question { width: WIDTH, ..Question::new(&title, &line, "Put away") }, |_| {}) {
                    Confirm::Open => {}
                    Confirm::Cancel => return (None, true),
                    Confirm::Yes => {
                        return (Some(Does::Ask(Ask::PutAway(username), Step::Putting)), false);
                    }
                }
            }
            Step::End(e) => {
                let (mut close, mut picked) = (false, None);
                let buttons: Vec<&str> = std::iter::once("Close").chain(e.then.label()).collect();
                let room = (ctx.content_rect().height() - 220.0).max(120.0);
                house::dialog(ctx, "starsheets_removal_end", WIDTH, &e.said.0, Some(&mut close), |ui| {
                    lines(ui, room, &e.said.1, &mut w.all);
                    picked = house::actions(ui, &buttons);
                });
                if picked == Some(1) {
                    let does = match e.then.clone() {
                        Then::Nothing => None,
                        Then::LookAgain => Some(Does::Again(w.who.clone())),
                        Then::PutAway => Some(Does::PutAway(username)),
                        Then::PutAgain => Some(Does::Ask(Ask::PutAway(username), Step::Putting)),
                        Then::Open(folder) => Some(Does::Open(folder)),
                    };
                    return (does, false);
                }
                if close || picked == Some(0) || starbase_design::typing::escape_pressed(ctx) {
                    return (None, true);
                }
            }
        }
        (None, false)
    }
}

fn wait(ctx: &egui::Context, title: &str) {
    house::wait(ctx, "people:remove:wait", title, "This can take a while.");
}

/// The lines, scrolling when they are more than `room` high.
fn lines(ui: &mut Ui, room: f32, all_lines: &[Line], all: &mut bool) {
    starbase_design::ui::dialog_scroll(ui, starbase_design::ui::window_scroll("removal-lines", room), |ui| {
        ui.spacing_mut().item_spacing.y = house::XS;
        let inset = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                ui.add_space(house::M - ui.spacing().item_spacing.x);
                ui.vertical(|ui| add(ui));
            });
        };
        for line in all_lines {
            match line {
                Line::Head(t) => {
                    ui.add_space(house::M);
                    house::label(ui, t, "");
                }
                Line::Item(t) => inset(ui, &mut |ui| house::text(ui, t)),
                Line::Small(t) => inset(ui, &mut |ui| house::note(ui, t)),
                Line::Names(names) => inset(ui, &mut |ui| {
                    let shown = if *all { names.len() } else { FEW };
                    for n in names.iter().take(shown) {
                        house::note(ui, n);
                    }
                    show_all(ui, "people:remove:all", names.len(), all);
                }),
                Line::Text(t) => {
                    house::text(ui, t);
                    ui.add_space(house::S);
                }
                Line::Dim(t) => house::note(ui, t),
            }
        }
    });
}

/// "Show all 7" under a list of more than [`FEW`], and back.
fn show_all(ui: &mut Ui, target: &str, n: usize, all: &mut bool) {
    if n <= FEW {
        return;
    }
    let r = ui.add(house::link(&if *all { "Show fewer".to_string() } else { format!("Show all {n}") }));
    house::target(ui.ctx(), target, r.rect);
    if r.clicked() {
        *all = !*all;
    }
}

/// In People, under everybody: the names that wait to be put away. Returns the one that was picked.
pub(crate) fn waiting_ui(ui: &mut Ui, waiting: &Waiting, all: &mut bool) -> Option<String> {
    let names = match waiting {
        Ok(names) if names.is_empty() => return None,
        Ok(names) => names,
        Err(()) => {
            house::gap(ui);
            house::label(ui, "Without an account", "Whether something is still kept under such a name can't be read just now.");
            return None;
        }
    };
    house::gap(ui);
    house::label(
        ui,
        "Without an account",
        "These names have no account, but something is still kept under them. Put it away and it goes to you, or to the owner who already has the files.",
    );
    let mut picked = None;
    for name in names.iter().take(if *all { names.len() } else { FEW }) {
        ui.push_id(("people-waiting", name), |ui| {
            let r = house::button_row(ui, &format!("people:put-away:{name}"), name, "", "Put away", true);
            if r.clicked() {
                picked = Some(name.clone());
            }
        });
    }
    show_all(ui, "people:waiting:all", names.len(), all);
    picked
}

#[cfg(test)]
#[path = "removal_tests.rs"]
mod tests;

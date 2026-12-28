//! People (owner, card 694): the sentences about removing somebody, and what the server told them
//! from. No drawing and no asking here: `removal.rs` does both.

use serde_json::Value as Json;
use starbase_design::ui::plural;

use crate::house::BIN_DAYS;

/// One line of a window.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    /// What stands under it goes to somebody, stays or ends.
    Head(String),
    Item(String),
    /// Smaller, about the line above.
    Small(String),
    /// Three of them, then a link that shows all.
    Names(Vec<String>),
    /// A sentence of its own.
    Text(String),
    Dim(String),
}
use Line::{Dim, Head, Item, Names, Small, Text};

/// How somebody is called: the name, or the username without one.
pub(crate) fn shown<'a>(name: &'a str, username: &'a str) -> &'a str {
    if name.trim().is_empty() { username } else { name.trim() }
}

fn links(n: u64) -> String {
    plural(n, "public link", "public links")
}

fn drives(n: u64) -> String {
    plural(n, "shared drive", "shared drives")
}

/// What the server says a removal would do (`GET api/users/removal?username=`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Preview {
    pub username: String,
    pub name: String,
    pub id: String,
    /// Why they can't be removed; there are no counts then.
    pub why: Option<String>,
    pub notebooks: u64,
    pub albums: u64,
    pub left_out: u64,
    pub albums_damaged: bool,
    pub links: u64,
    pub links_in_bin: u64,
    pub drives: u64,
    pub drives_unread: u64,
    /// Drives with nobody else in them, and who gets those (username, name).
    pub drives_left: Vec<String>,
    pub drives_to: (String, String),
}

impl Preview {
    /// None: something is missing, so nothing can be said (never "none").
    pub(crate) fn read(v: &Json) -> Option<Self> {
        let text = |v: &Json| v.as_str().map(str::to_string);
        let mut p = Preview {
            username: text(&v["username"])?,
            name: text(&v["name"])?,
            id: text(&v["id"]).filter(|id| !id.is_empty())?,
            why: text(&v["why"]),
            ..Preview::default()
        };
        if p.why.is_some() {
            return Some(p);
        }
        for (into, from) in [
            (&mut p.notebooks, "notebooks"),
            (&mut p.albums, "albums"),
            (&mut p.left_out, "album_pictures_left"),
            (&mut p.links, "links"),
            (&mut p.links_in_bin, "links_in_bin"),
            (&mut p.drives, "drives"),
        ] {
            *into = v[from].as_u64()?;
        }
        // Which ones, by id: nobody can read their names.
        p.drives_unread = v["drives_unread"].as_array()?.len() as u64;
        p.albums_damaged = v["albums_damaged"].as_bool()?;
        let left = &v["drives_left"];
        p.drives_left = left["names"].as_array()?.iter().map(text).collect::<Option<_>>()?;
        p.drives_to = (text(&left["to"]).unwrap_or_default(), text(&left["to_name"]).unwrap_or_default());
        Some(p)
    }

    fn who(&self) -> &str {
        shown(&self.name, &self.username)
    }

    pub(crate) fn any_link(&self) -> bool {
        self.links + self.links_in_bin > 0
    }

    /// The switch that ends their public links: its label and its hint. None: there are none.
    pub(crate) fn switch(&self) -> Option<(String, String)> {
        let (who, bin) = (self.who(), self.links_in_bin);
        if self.links > 0 {
            let more = if bin > 0 { format!(" Also stops {bin} for something in the Bin.") } else { String::new() };
            let what = if self.links == 1 { "A link that opens" } else { "Links that open" };
            return Some((format!("Stop {}", links(self.links)), format!("{what} {who}'s files without an account. This can't be undone.{more}")));
        }
        (bin > 0).then(|| {
            let hint = format!("{} again if you put that back. Stopping can't be undone.", if bin == 1 { "It opens" } else { "They open" });
            (format!("Stop {} to something in the Bin", links(bin)), hint)
        })
    }

    /// What goes where, what stays and what ends. `end`: the switch is on.
    pub(crate) fn lines(&self, me: &str, end: bool) -> Vec<Line> {
        let who = self.who();
        let mut out = vec![Head("Goes to you".into()), Item(format!("Files, in a folder named “Removed – {}”", self.username))];
        if self.notebooks > 0 {
            out.push(Item(plural(self.notebooks, "notebook", "notebooks")));
        }
        if self.albums_damaged {
            out.push(Item(format!("No albums: {who}'s list of them is damaged. It is kept aside.")));
        } else if self.albums > 0 {
            out.push(Item(plural(self.albums, "album", "albums")));
            if self.left_out > 0 {
                out.push(Small(drop_out(self.left_out, "drops out", "drop out", "you")));
            }
        }
        out.push(Item(format!("What is in {who}'s Bin, into your Bin")));
        if !self.drives_left.is_empty() {
            if self.drives_to.0 != me {
                out.push(Head(format!("Goes to {}, the first owner", shown(&self.drives_to.1, &self.drives_to.0))));
            }
            let n = self.drives_left.len() as u64;
            out.push(Item(format!("{} with nobody else in {}:", drives(n), if n == 1 { "it" } else { "them" })));
            out.push(Names(self.drives_left.clone()));
        }

        out.push(Head("Stays".into()));
        out.push(Item(format!("What {who} shared with others")));
        let theirs = format!("{} to {who}'s files", links(self.links));
        if self.links > 0 && !end {
            out.push(Item(theirs.clone()));
        }
        if self.links_in_bin > 0 && !end {
            let bin = self.links_in_bin;
            let opens = if bin == 1 { "it opens" } else { "they open" };
            out.push(if self.links > 0 {
                Small(format!("{bin} more {} for something in the Bin: {opens} again if you put that back.", if bin == 1 { "is" } else { "are" }))
            } else {
                Item(format!("{} to something in {who}'s Bin: {opens} again if you put that back", links(bin)))
            });
        }
        if self.drives + self.drives_unread + self.drives_left.len() as u64 > 0 {
            out.push(Item(format!("Public links in shared drives, also those {who} made")));
        }

        out.push(Head("Ends".into()));
        if end && self.links > 0 {
            out.push(Item(theirs));
        }
        let shared = format!("What others shared with {who}");
        out.push(Item(if self.drives > 0 { format!("{shared}, and {who}'s place in {}", drives(self.drives)) } else { shared }));
        if self.drives_unread > 0 {
            let n = self.drives_unread;
            let whose = if n == 1 { "it" } else { "them" };
            out.push(Small(format!(
                "{} can't be read now. Look afterwards who is in {whose}.",
                plural(n, "more shared drive", "more shared drives")
            )));
        }
        out.push(Item(format!("Names {who} gave in Photos, and {who}'s settings")));
        out
    }
}

/// `may`: who may not pass them on.
fn drop_out(n: u64, one: &str, many: &str, may: &str) -> String {
    let (verb, they) = if n == 1 { (one, "it is") } else { (many, "they are") };
    let of = if n == 1 { "another person's" } else { "other people's" };
    let pass = if n == 1 { "it" } else { "them" };
    format!("{} {verb} of them: {they} {of}, and {may} may not pass {pass} on.", plural(n, "picture", "pictures"))
}

pub(crate) fn first_lines(who: &str) -> String {
    format!("{who} is signed out everywhere. Typing that isn't saved yet can be lost. This can't be undone.")
}

/// The one thing that is lost for good.
pub(crate) fn locked(who: &str) -> String {
    format!(
        "If {who} has pictures in Locked, nobody can open them in Starbase any more, you neither. Only {who} can take them out, before you \
         remove {who}'s account."
    )
}

/// The last part of a path.
pub(crate) fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// What the server did, for a removal (`DELETE api/users`) and for "Put away" (`POST api/users/removal`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Report {
    /// Who has it now, username and name, when the server says: whoever puts it away isn't always the one.
    pub to: Option<(String, String)>,
    /// Only where the one who asked can open it.
    pub folder: Option<String>,
    /// Whose Drive it is in otherwise, when that is known.
    pub folder_of: Option<(String, String)>,
    /// Whose Bins got what was in theirs.
    pub bin_to: Vec<String>,
    pub notebooks: u64,
    pub albums: u64,
    pub left_out: u64,
    pub names_off: u64,
    pub drives_left: u64,
    pub drives_to: (String, String),
    /// What couldn't leave the Bin: paths, and how many locked pictures.
    pub stayed: Vec<String>,
    /// What the owner has to know beside that.
    pub message: Option<String>,
}

impl Report {
    /// None: this isn't the answer of a server that did it.
    pub(crate) fn read(v: &Json) -> Option<Self> {
        if v["ok"].as_bool() != Some(true) {
            return None;
        }
        let text = |v: &Json| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let list = |v: &Json| v.as_array().into_iter().flatten().filter_map(text).collect::<Vec<_>>();
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        let person = |v: &Json| Some((text(&v["username"])?, text(&v["name"]).unwrap_or_default()));
        Some(Report {
            to: person(&v["to"]),
            folder: text(&v["folder"]),
            folder_of: person(&v["folder_of"]),
            bin_to: list(&v["bin_to"]),
            notebooks: n("notebooks"),
            albums: n("albums"),
            left_out: n("album_pictures_left"),
            names_off: n("albums_names_off"),
            drives_left: n("drives_left"),
            drives_to: person(&v["drives_to"]).unwrap_or_default(),
            stayed: list(&v["stayed"]),
            // "Put away" says what stayed in its `message` too; the window lists that itself.
            message: text(if v["stayed"].is_array() { &v["albums_message"] } else { &v["message"] }),
        })
    }

    fn files(&self) -> Option<Line> {
        let mine = self.folder.as_ref().map(|f| format!("Files: in “{}” in your Drive", last(f)));
        mine.or_else(|| self.folder_of.as_ref().map(|(u, name)| format!("Files: in {}'s Drive", shown(name, u)))).map(Item)
    }

    /// Who has it now, when that isn't the one who asked.
    fn another(&self, me: &str) -> Option<&str> {
        self.to.as_ref().filter(|(u, _)| u != me).map(|(u, name)| shown(name, u))
    }

    fn albums(&self, me: &str) -> Vec<Line> {
        let another = self.another(me);
        let (with, to) = (another.map_or("yours".into(), |n| format!("{n}'s")), another.unwrap_or("you"));
        let mut out = Vec::new();
        if self.albums > 0 {
            out.push(Item(format!("{}: with {with}", plural(self.albums, "album", "albums"))));
        }
        if self.left_out > 0 {
            out.push(Small(drop_out(self.left_out, "dropped out", "dropped out", to)));
        }
        if self.names_off > 0 {
            out.push(Small(format!("Names on faces are off now in {} that came to {to}.", plural(self.names_off, "shared album", "shared albums"))));
        }
        out
    }

    /// Whose Bins: "in your Bin", "in Sam's Bin and your Bin". `call`: a username's name.
    fn bins(&self, me: &str, call: &dyn Fn(&str) -> String) -> Option<String> {
        let mut whose: Vec<String> = self.bin_to.iter().filter(|u| *u != me).map(|u| format!("{}'s Bin", call(u))).collect();
        if self.bin_to.iter().any(|u| u == me) {
            whose.insert(0, "your Bin".into());
        }
        let end = whose.pop()?;
        Some(if whose.is_empty() { format!("in {end}") } else { format!("in {} and {end}", whose.join(", ")) })
    }

    /// After a removal. `ended`: the choice about public links, when there were any.
    pub(crate) fn removed(&self, who: &str, me: &str, ended: Option<bool>, call: &dyn Fn(&str) -> String) -> Vec<Line> {
        let mut out: Vec<Line> = self.files().into_iter().collect();
        if self.notebooks > 0 {
            out.push(Item(format!("{}: with yours, marked “(from {who})”", plural(self.notebooks, "notebook", "notebooks"))));
        }
        out.extend(self.albums(me));
        if self.drives_left > 0 {
            let to = if self.drives_to.0 == me { "you" } else { shown(&self.drives_to.1, &self.drives_to.0) };
            out.push(Item(if to.is_empty() {
                format!("{}: now with the first owner", drives(self.drives_left))
            } else {
                format!("{}: now with {to}", drives(self.drives_left))
            }));
        }
        if let Some(bins) = self.bins(me, call) {
            out.push(Item(format!("What was in {who}'s Bin: {bins}, until {BIN_DAYS} days after {who} deleted it.")));
        }
        out.push(Item(format!("What {who} shared with others is still shared.")));
        match ended {
            Some(true) => out.push(Item(format!("Public links to {who}'s files have stopped."))),
            Some(false) => out.push(Item(format!("Public links to {who}'s files were not stopped."))),
            None => {}
        }
        out.extend(self.message.clone().map(Text));
        out
    }

    /// After "Put away" of what was kept under `name`.
    pub(crate) fn put_away(&self, me: &str, call: &dyn Fn(&str) -> String) -> Vec<Line> {
        let first = self.another(me).map(|n| Text(format!("{n} had the files already, so the rest went to {n} too.")));
        let mut out: Vec<Line> = first.into_iter().chain(self.files()).collect();
        out.extend(self.albums(me));
        if let Some(bins) = self.bins(me, call) {
            out.push(Item(format!("What was in the Bin: {bins}, until {BIN_DAYS} days after it was deleted.")));
        }
        if !self.stayed.is_empty() {
            let at = self.folder.as_ref().map(|f| format!(", in the hidden folder .bin in “{}”", last(f))).unwrap_or_default();
            out.push(Item(format!("These could not go to a Bin and stay deleted{at}:")));
            out.push(Names(self.stayed.iter().map(|p| last(p).to_string()).collect()));
        }
        if out.is_empty() {
            out.push(Item("What was still kept under this name is put away.".into()));
        }
        out.extend(self.message.clone().map(Text));
        out
    }
}

/// What "Put away" does, before it is done. Who gets it is known only by then.
pub(crate) fn put_away_does(name: &str) -> String {
    format!(
        "What is still kept under this name goes to you: files in a folder whose name begins with “Removed – {name}”, and what is left of the \
         albums and the Bin. If another owner has the files already, it goes to that owner. Pictures that the new owner may not pass on drop \
         out of the albums. Putting it away doesn't change public links. This can't be undone."
    )
}

/// A second folder of that name is "Removed – ann (2)".
fn look_for(name: &str) -> String {
    format!("look for a folder whose name begins with “Removed – {name}” in your Drive")
}

/// How the server begins these two refusals; the window's title says the same.
const HALF: &str = "The account is removed, but their files and shares may not all be put away yet. ";
const NOT_YET: &str = "Not everything is put away yet. ";

fn reason(said: &str) -> &str {
    let said = said.strip_prefix(HALF).unwrap_or(said);
    said.strip_prefix(NOT_YET).unwrap_or(said)
}

/// How a removal or a "Put away" ended other than well: a title and what stands under it.
pub(crate) type Said = (String, Vec<Line>);

pub(crate) fn cant(who: &str, why: &str) -> Said {
    (format!("{who} can't be removed yet"), vec![Text(why.into())])
}

/// Still there although the server was asked: `why` it said no. `again`: trying again can help.
pub(crate) fn still_there(who: &str, why: &str, again: bool) -> Said {
    let mut lines = vec![Text(why.into())];
    if again {
        lines.push(Dim(format!("{who} can still sign in. Try again to finish.")));
    }
    (format!("{who} still has an account"), lines)
}

/// Nobody knows how it ended: no answer, and the account is still there.
pub(crate) fn no_answer(who: &str) -> Said {
    let line = format!(
        "{who} may be removed already, or be so in a moment. Close this and look in People: if {who} is still there after a minute, try again."
    );
    ("No answer from the server".into(), vec![Text(line)])
}

/// The account couldn't be looked up afterwards.
pub(crate) fn maybe(who: &str, why: Option<&str>) -> Said {
    let mut lines = vec![Text(why.unwrap_or("No answer came from the server.").into())];
    lines.push(Text(format!(
        "Whether {who} still has an account can't be read now. Look in People: if {who} is still there after a minute, try again."
    )));
    (format!("{who} may be removed already"), lines)
}

/// The account is gone, and nothing waits under its name.
pub(crate) fn nobody(who: &str, username: &str) -> Said {
    let line = format!("Another owner may have removed {who} just now. Then the files went to them. If it was you, {}.", look_for(username));
    (format!("{who} has no account any more"), vec![Text(line)])
}

/// The account is gone, and something is still kept under its name.
pub(crate) fn half(who: &str, why: Option<&str>) -> Said {
    let why = why.map_or("No answer came from the server. It may still be busy with it.", reason);
    // The title has one line, and a long name would push its end out of view.
    let lines = vec![Text(format!("{who} is removed.")), Text(why.into()), Text("What is left waits in People, under Without an account.".into())];
    ("Not everything is put away yet".into(), lines)
}

pub(crate) fn not_yet(why: &str) -> Said {
    ("Not everything is put away yet".into(), vec![Text(reason(why).into())])
}

pub(crate) fn put_no_answer(name: &str) -> Said {
    let line = format!(
        "“{name}” may be put away already, or be so in a moment. Close this and look in People: if it is still there after a minute, try again."
    );
    ("No answer from the server".into(), vec![Text(line)])
}

pub(crate) fn put_already(name: &str) -> Said {
    let line = format!(
        "You or another owner may have done it just now. If it was you, {}. If it isn't there, another owner may have the files.",
        look_for(name)
    );
    (format!("“{name}” is put away already"), vec![Text(line)])
}

#[cfg(test)]
#[path = "removal_words_tests.rs"]
mod tests;

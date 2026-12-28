//! "Move to bin" on pictures that aren't mine (card 586): Shared with me, Shared drives, and an opened folder
//! of another person or drive. They go to the Bin of whoever has the folder, so nothing goes at once: the
//! server says which of them I may bin and could bring back, and whose Bin that is (`{"op": "ask_bin"}`,
//! which changes nothing), then a question says it, and only a yes starts the job (batch.rs), whose bar has
//! the Undo. Targets: `photos-bin:ok`, `photos-bin:cancel`.

use super::*;
use starbase_design::ui::job_bar::thousands;
use std::collections::BTreeMap;

/// Why nothing of what is chosen can go.
pub(super) const ONLY_LOOK: &str = "You can only look at these";
const NONE_MAY: &str = "Nothing was moved: you can only look at these, or couldn't bring them back.";

/// What is asked to go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::home) struct Wanted {
    /// The files of each picture (one with a RAW file beside it is both): all of them go, or none.
    pub pictures: Vec<Vec<String>>,
    /// Chosen too, but only to look at.
    pub left_out: usize,
    /// File id → name.
    pub names: HashMap<String, String>,
}

/// What goes when the answer is yes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Go {
    pub ids: Vec<String>,
    pub pictures: usize,
    pub left_out: usize,
    /// Whose Bins: the job puts nothing in another one.
    pub spaces: Vec<String>,
    /// "Ann's Bin", as the bar names it.
    pub place: String,
    pub names: HashMap<String, String>,
    /// RAW file → the picture it goes with.
    pub with: HashMap<String, String>,
}

/// The page the pictures were chosen on.
type Here = (bool, Option<String>, photos::albums::Tab);

/// One question at a time.
#[derive(Default)]
pub(super) enum Asking {
    #[default]
    No,
    /// The server is asked, from this page.
    Server(Wanted, Here),
    /// The person is asked: (title, line).
    Person(Go, String, String),
}

/// "Ann's Bin" / "the Bin of Garden club" / "your Bin".
fn bin_of(space: &str, mine: &str, name: &str) -> String {
    match space {
        _ if space == mine => "your Bin".into(),
        _ if space.starts_with('+') => format!("the Bin of {name}"),
        _ => format!("{name}\u{2019}s Bin"),
    }
}

/// What goes of `want`, and the question about it. `may`: file id → whose Bin. None: nothing may go.
fn question(want: Wanted, may: &Json, mine: &str, name: impl Fn(&str) -> String) -> Option<(Go, String, String)> {
    let mut go = Go { left_out: want.left_out, names: want.names, ..Default::default() };
    let mut bins: BTreeMap<String, usize> = BTreeMap::new();
    for files in want.pictures {
        // A picture and its RAW file lie in one folder, so in one Bin.
        match files.iter().map(|id| may[id.as_str()].as_str()).collect::<Option<Vec<_>>>().as_deref() {
            Some([space, ..]) => {
                *bins.entry(space.to_string()).or_default() += 1;
                go.pictures += 1;
                go.with.extend(files[1..].iter().map(|raw| (raw.clone(), files[0].clone())));
                go.ids.extend(files);
            }
            _ => go.left_out += 1,
        }
    }
    let first = go.ids.first()?.clone();
    let one = go.pictures == 1;
    let title = match go.names.get(&first).filter(|_| one) {
        Some(n) => format!("Move \u{201c}{n}\u{201d} to the Bin?"),
        None if one => "Move this picture to the Bin?".into(),
        None => format!("Move {} pictures to the Bin?", thousands(go.pictures)),
    };
    let (it, them) = if one { ("It goes", "it") } else { ("They go", "them") };
    let named: Vec<(&str, usize, String)> = bins.iter().map(|(s, n)| (s.as_str(), *n, bin_of(s, mine, &name(s)))).collect();
    let (place, whose, later) = match named.as_slice() {
        [(space, _, bin)] => {
            let later = match *space {
                s if s == mine => String::new(),
                s if s.starts_with('+') => format!(" Later only those who can edit there can bring {them} back."),
                s => format!(" Later only {} can bring {them} back.", name(s)),
            };
            (bin.clone(), format!("{it} to {bin}."), later)
        }
        many => {
            let parts: Vec<String> = many.iter().map(|(_, n, bin)| format!("{} to {bin}", thousands(*n))).collect();
            let (last, before) = parts.split_last().expect("some");
            let later = " Later only the people whose Bins these are can bring them back.".to_string();
            (format!("{} Bins", many.len()), format!("They go to more than one Bin: {} and {last}.", before.join(", ")), later)
        }
    };
    let left = match go.left_out {
        0 => String::new(),
        1 => " 1 is left out: you can only look at it, or couldn\u{2019}t bring it back.".into(),
        n => format!(" {} are left out: you can only look at them, or couldn\u{2019}t bring them back.", thousands(n)),
    };
    let line = format!("{whose} You can undo this right after.{later}{left}");
    go.place = place;
    go.spaces = bins.into_keys().collect();
    Some((go, title, line))
}

impl Home {
    fn bin_here(&self) -> Here {
        let p = &self.photos;
        (p.on, p.folder.clone(), p.alb.tab)
    }

    /// Move to bin was clicked on others' pictures: asks the server what may go.
    pub(super) fn ask_bin(&mut self, ctx: &egui::Context, want: Wanted) {
        if !matches!(self.bin_asking, Asking::No) {
            return;
        }
        if want.pictures.is_empty() {
            return self.photos.say(ctx, format!("{ONLY_LOOK}."), None);
        }
        // The bar shows one job, and its Undo must be this one's.
        if self.job_running() {
            return self.photos.say(ctx, "Something is still being moved. Try again when that is done.".into(), None);
        }
        let ids: Vec<&String> = want.pictures.iter().flatten().collect();
        let body = serde_json::json!({"op": "ask_bin", "ids": ids}).to_string().into_bytes();
        call_any(&self.store, &self.inbox, ctx, Method::Post, "api/files/batch".into(), Some(body), |r| {
            Reply::AskBin(r.map(|b| serde_json::from_slice(&b).unwrap_or_default()).map_err(|e| e.1))
        });
        self.bin_asking = Asking::Server(want, self.bin_here());
    }

    /// What may go. Until the question is answered nothing has changed, whatever went wrong here.
    pub(super) fn ask_bin_reply(&mut self, ctx: &egui::Context, r: Result<Json, String>) {
        let Asking::Server(want, asked_on) = std::mem::take(&mut self.bin_asking) else { return };
        // Gone to another page meanwhile: a question there would be about pictures nobody sees.
        if asked_on != self.bin_here() {
            return;
        }
        match r {
            Ok(v) if v["may"].is_object() => {
                let mine = self.space.clone();
                match question(want, &v["may"], &mine, |s| self.owner_name(s)) {
                    Some((go, title, line)) => self.bin_asking = Asking::Person(go, title, line),
                    None => self.photos.say_long(ctx, NONE_MAY.into(), None),
                }
            }
            Ok(_) => self.error = Some("Nothing was moved to the Bin. Try again.".into()),
            Err(e) => self.error = Some(format!("Nothing was moved to the Bin. {e}")),
        }
        ctx.request_repaint();
    }

    pub(super) fn bin_question_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::Confirm;
        let Asking::Person(_, title, line) = &self.bin_asking else { return };
        match house::confirm(ctx, "photos-bin", title, line, "Move to bin") {
            Confirm::Yes => {
                let Asking::Person(go, ..) = std::mem::take(&mut self.bin_asking) else { return };
                if self.job_running() {
                    return self.photos.say(ctx, "Something is still being moved. Try again when that is done.".into(), None);
                }
                // An older note's Undo is not for this.
                self.photos.pick.note = None;
                self.photos.take_out(&go.ids);
                self.bin_theirs_as_job(ctx, go);
            }
            Confirm::Cancel => self.bin_asking = Asking::No,
            Confirm::Open => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want(pictures: &[&[&str]], left_out: usize) -> Wanted {
        let pictures: Vec<Vec<String>> = pictures.iter().map(|p| p.iter().map(|s| s.to_string()).collect()).collect();
        let names = pictures.iter().flatten().map(|id| (id.clone(), format!("{id}.jpg"))).collect();
        Wanted { pictures, left_out, names }
    }
    fn name(s: &str) -> String {
        match s {
            "ann" => "Ann",
            "+d1" => "Garden club",
            _ => "Cem",
        }
        .into()
    }

    #[test]
    fn the_question_says_whose_bin_and_what_is_left_out() {
        let (go, title, line) = question(want(&[&["a"]], 0), &serde_json::json!({"a": "ann"}), "me", name).unwrap();
        assert_eq!(title, "Move \u{201c}a.jpg\u{201d} to the Bin?");
        assert_eq!(line, "It goes to Ann\u{2019}s Bin. You can undo this right after. Later only Ann can bring it back.");
        assert_eq!((go.place.as_str(), go.spaces), ("Ann\u{2019}s Bin", vec!["ann".to_string()]));
        // c has a RAW file that may not go: neither of the two does.
        let may = serde_json::json!({"a": "ann", "b": "ann", "c": "ann", "d": "+d1"});
        let (go, title, line) = question(want(&[&["a", "b"], &["c", "c2"], &["d"]], 2), &may, "me", name).unwrap();
        assert_eq!((title.as_str(), go.ids), ("Move 2 pictures to the Bin?", vec!["a".to_string(), "b".into(), "d".into()]));
        assert_eq!((go.pictures, go.left_out, go.place.as_str()), (2, 3, "2 Bins"));
        assert_eq!(
            line,
            "They go to more than one Bin: 1 to the Bin of Garden club and 1 to Ann\u{2019}s Bin. You can undo this right after. \
             Later only the people whose Bins these are can bring them back. \
             3 are left out: you can only look at them, or couldn\u{2019}t bring them back."
        );
        let (_, _, line) = question(want(&[&["d"]], 0), &may, "me", name).unwrap();
        assert!(line.contains("the Bin of Garden club") && line.contains("those who can edit there"), "{line}");
        assert!(question(want(&[&["x"], &["y"]], 1), &may, "me", name).is_none());
    }
}

#[cfg(test)]
#[path = "photo_bin_tests.rs"]
mod driven;

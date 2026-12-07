//! The folder picker's browsing state (card 293 S4): where you are, the folder list, the selection, keys and
//! the main button's words, with no drawing and no network. The Drive's picker (app `folderpick.rs`) draws on
//! top of it; Docs and Slides can use it too. The caller answers [`Ask::Browse`] with [`FolderBrowse::set_folders`].


/// One top-level place you can pick from.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// What the caller knows the place by ("" = your own My files in Settings).
    pub id: String,
    /// What the strip and the breadcrumb show.
    pub label: String,
}

/// One folder in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub name: String,
    /// A dim note at the right ("in use", "shared"), or "".
    pub note: String,
    /// Shows the ▸ arrow (it may have folders inside).
    pub inside: bool,
    /// Why it can't be chosen (greyed out, the reason on hover). You can still go inside.
    pub blocked: Option<String>,
}

impl Folder {
    /// A plain folder that may have folders inside.
    pub fn named(name: impl Into<String>) -> Self {
        Folder { name: name.into(), inside: true, ..Folder::default() }
    }
}

/// What the picker wants from its caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// List the folders inside `at` ("a/b", "" = the top) of `place`, then call `set_folders`.
    Browse { place: String, at: String },
    /// The main button: use this folder.
    Use { place: String, at: String },
    /// Cancel, ✕ or Esc: close without choosing.
    Cancel,
}

/// A key the picker reacts to (kept apart from egui so the tests can press them).
#[derive(Clone, Debug, PartialEq)]
pub enum Press {
    Up,
    Down,
    In,
    Out,
    Main,
    Cancel,
    /// Typed letters, with the time (seconds) they came.
    Typed(String, f64),
}

/// Typed letters within this many seconds of each other add up ("ho" → Holidays).
const TYPE_AHEAD: f64 = 1.0;

/// in the same name, the folder it sits in is added ("Work · Photos") so they can be told apart.
pub fn short_name(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

pub fn short_places(mut places: Vec<Place>) -> Vec<Place> {
    let names: Vec<String> = places.iter().map(|p| short_name(&p.label).to_string()).collect();
    for (i, place) in places.iter_mut().enumerate() {
        let twice = names.iter().filter(|n| **n == names[i]).count() > 1;
        let path = place.label.trim_end_matches('/');
        let parent = path.rsplit('/').nth(1).filter(|p| !p.is_empty());
        place.label = match (twice, parent) {
            (true, Some(parent)) => format!("{} · {parent}", names[i]),
            _ => names[i].clone(),
        };
    }
    places
}

pub struct FolderBrowse {
    pub title: String,
    /// First word of the main button: "Use", "Add", "Move to".
    pub verb: String,
    /// Prefix of every test target, e.g. "settings:folders:drive".
    pub prefix: String,
    pub places: Vec<Place>,
    pub place: usize,
    pub at: Vec<String>,
    pub folders: Vec<Folder>,
    pub loading: bool,
    pub selected: Option<usize>,
    /// Why the folder you are in can't be used itself (see [`Self::block_here`]).
    pub here_blocked: Option<String>,
    pub typed: String,
    pub typed_at: f64,
}

impl FolderBrowse {
    /// A picker looking at `at` ("a/b") in the place with id `place` (the first place when
    /// unknown). Call [`Self::browse`] to get its first [`Ask::Browse`].
    pub fn new(title: &str, verb: &str, prefix: &str, places: Vec<Place>, place: &str, at: &str) -> Self {
        let index = places.iter().position(|p| p.id == place).unwrap_or(0);
        let places = short_places(places);
        FolderBrowse {
            title: title.to_string(),
            verb: verb.to_string(),
            prefix: prefix.to_string(),
            places,
            place: index,
            at: at.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect(),
            folders: Vec::new(),
            loading: true,
            selected: None,
            here_blocked: None,
            typed: String::new(),
            typed_at: f64::NEG_INFINITY,
        }
    }

    /// Swap in a fresh list of places (the account's folders arrived after the picker opened,
    /// e.g. right after the owner gave this account a server folder). Stays in the same place
    /// when it is still there; true when the list changed.
    pub fn set_places(&mut self, places: Vec<Place>) -> bool {
        let places = short_places(places);
        if places.iter().map(|p| &p.id).eq(self.places.iter().map(|p| &p.id)) {
            return false;
        }
        let id = self.place_id().to_string();
        self.place = places.iter().position(|p| p.id == id).unwrap_or(0);
        self.places = places;
        true
    }

    pub fn place_id(&self) -> &str {
        self.places.get(self.place).map_or("", |p| p.id.as_str())
    }

    pub fn place_label(&self) -> &str {
        self.places.get(self.place).map_or("", |p| p.label.as_str())
    }

    /// The folder you are in, "a/b" ("" = the top of the place).
    pub fn at(&self) -> String {
        self.at.join("/")
    }

    /// Asks for the folders where the picker is looking now.
    pub fn browse(&self) -> Ask {
        Ask::Browse { place: self.place_id().to_string(), at: self.at() }
    }

    /// The answer to a [`Ask::Browse`]. An answer for somewhere the picker has since left is
    /// dropped, so a slow reply can't fill the wrong list.
    pub fn set_folders(&mut self, place: &str, at: &str, folders: Vec<Folder>) {
        if place == self.place_id() && at == self.at() {
            self.folders = folders;
            self.loading = false;
            self.selected = None;
        }
    }

    /// Marks the folder you are in as unusable (`Some(why)`), e.g. a view-only shared folder or
    /// the folder being moved: with no row selected the main button is then off. Call it right
    /// after [`Self::set_folders`]; going elsewhere clears it.
    pub fn block_here(&mut self, place: &str, at: &str, why: Option<String>) {
        if place == self.place_id() && at == self.at() {
            self.here_blocked = why;
        }
    }

    pub fn go(&mut self, place: usize, at: Vec<String>) -> Ask {
        (self.place, self.at) = (place, at);
        (self.folders, self.loading, self.selected, self.here_blocked) = (Vec::new(), true, None, None);
        self.browse()
    }

    /// Goes inside folder `i` of the list.
    pub fn enter(&mut self, i: usize) -> Option<Ask> {
        let name = self.folders.get(i)?.name.clone();
        let mut at = self.at.clone();
        at.push(name);
        Some(self.go(self.place, at))
    }

    /// Goes up one level (nothing at the top of a place).
    pub fn up(&mut self) -> Option<Ask> {
        let mut at = self.at.clone();
        at.pop()?;
        Some(self.go(self.place, at))
    }

    /// The breadcrumb: the place, then each folder down to where you are.
    pub fn crumbs(&self) -> Vec<String> {
        std::iter::once(self.place_label().to_string()).chain(self.at.iter().cloned()).collect()
    }

    /// The folder the main button would use: the selected row, else the folder you are in.
    pub fn target(&self) -> Vec<String> {
        let mut at = self.at.clone();
        if let Some(f) = self.selected.and_then(|i| self.folders.get(i)) {
            at.push(f.name.clone());
        }
        at
    }

    /// The main button's words: "Use 2026", "Use My files".
    pub fn main_label(&self) -> String {
        let target = self.target();
        format!("{} {}", self.verb, target.last().map_or(self.place_label(), String::as_str))
    }

    /// Whether the main button works: not while loading, not on a greyed-out row.
    pub fn main_on(&self) -> bool {
        !self.loading
            && match self.selected.and_then(|i| self.folders.get(i)) {
                Some(f) => f.blocked.is_none(),
                None => self.here_blocked.is_none(),
            }
    }

    /// "Will use: My files › Pictures › 2026".
    pub fn will_use(&self) -> String {
        let parts: Vec<String> = std::iter::once(self.place_label().to_string()).chain(self.target()).collect();
        format!("Will use: {}", parts.join(" › "))
    }

    pub fn chosen(&self) -> Option<Ask> {
        self.main_on().then(|| Ask::Use { place: self.place_id().to_string(), at: self.target().join("/") })
    }

    /// Selects row `i` (a greyed-out row can't be selected).
    pub fn select(&mut self, i: usize) {
        if self.folders.get(i).is_some_and(|f| f.blocked.is_none()) {
            self.selected = Some(i);
        }
    }

    /// A key press (see the module docs).
    pub fn press(&mut self, key: Press) -> Option<Ask> {
        let open: Vec<usize> = (0..self.folders.len()).filter(|&i| self.folders[i].blocked.is_none()).collect();
        match key {
            Press::Down => {
                let next = match self.selected {
                    None => open.first(),
                    Some(s) => open.iter().find(|&&i| i > s).or(open.last()),
                };
                self.selected = next.copied();
                None
            }
            Press::Up => {
                let next = match self.selected {
                    None => open.last(),
                    Some(s) => open.iter().rev().find(|&&i| i < s).or(open.first()),
                };
                self.selected = next.copied();
                None
            }
            Press::In => self.selected.and_then(|i| self.enter(i)),
            Press::Out => self.up(),
            Press::Main => self.chosen(),
            Press::Cancel => Some(Ask::Cancel),
            Press::Typed(letters, now) => {
                if now - self.typed_at > TYPE_AHEAD {
                    self.typed.clear();
                }
                self.typed_at = now;
                self.typed.push_str(&letters.to_lowercase());
                let hit = open.iter().find(|&&i| self.folders[i].name.to_lowercase().starts_with(&self.typed));
                if let Some(&i) = hit {
                    self.selected = Some(i);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browse() -> FolderBrowse {
        let places = vec![Place { id: String::new(), label: "My files".into() }, Place { id: "m1".into(), label: "a/Media".into() }];
        let mut b = FolderBrowse::new("Save in", "Save in", "t", places, "", "Home");
        let mut locked = Folder::named("Locked");
        locked.blocked = Some("View only".into());
        b.set_folders("", "Home", vec![Folder::named("Garden"), locked, Folder::named("Kitchen")]);
        b
    }

    #[test]
    fn browse_state_needs_no_drawing() {
        let mut b = browse();
        assert_eq!(b.places[1].label, "Media", "places show their last path part");
        assert_eq!(b.crumbs(), ["My files", "Home"]);
        assert_eq!(b.press(Press::Down), None);
        assert_eq!(b.press(Press::Down), None);
        assert_eq!(b.main_label(), "Save in Kitchen", "the view-only row is skipped");
        assert_eq!(b.press(Press::Main), Some(Ask::Use { place: String::new(), at: "Home/Kitchen".into() }));
        assert_eq!(b.press(Press::In), Some(Ask::Browse { place: String::new(), at: "Home/Kitchen".into() }));
        b.set_folders("", "Home", vec![Folder::named("Stale")]);
        assert!(b.loading && b.folders.is_empty(), "a reply for a folder already left is dropped");
        b.block_here("", "Home/Kitchen", Some("View only".into()));
        b.set_folders("", "Home/Kitchen", vec![]);
        assert!(!b.main_on(), "a view-only folder can't be used");
        assert_eq!(b.press(Press::Out), Some(Ask::Browse { place: String::new(), at: "Home".into() }));
        assert_eq!(b.press(Press::Cancel), Some(Ask::Cancel));
    }
}

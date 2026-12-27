//! Card 397: what the ONE Settings window shows, for every app, as data. Each setting is one
//! entry: its id, label, one plain sentence, the control, where its value is kept, and hidden
//! search words. The window (card 397 slice 1b) draws from this list, so a new app setting is a
//! new entry here and nothing else (an account-kept one also needs its name in
//! `settings::NAMES`, as every account setting does).
//!
//! Also [`SettingsState`]: what the window remembers while it is open (the section shown, the
//! search text, choices waiting for Save). Both parts that draw the window today (the account
//! part and the app's own part) share it, so moving between their sections never drops a choice.
//!
//! No egui (except the one helper that keeps the state in egui's memory) and no I/O.

/// The apps. The caller's own app is the "This app" group of the left list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    Sheets,
    Docs,
    Slides,
    Photos,
    Drive,
}

/// The three groups of the left list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// The app the window was opened from.
    This,
    /// Settings that belong to no one app (Appearance, Folders, Backups...).
    Every,
    /// Other apps' own sections, reachable from every app.
    Other,
}

/// When a choice takes effect (the grey pill at the top of a section).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    /// Applies the moment it is changed; Cancel does not undo it.
    Instant,
    /// Kept only when Save is pressed; Cancel drops it.
    Save,
    /// Shows at once as a preview; Save keeps it, Cancel puts it back.
    PreviewSave,
}

impl Apply {
    /// The words on the section's pill.
    pub fn pill(self) -> &'static str {
        match self {
            Apply::Instant => "Applies at once",
            Apply::Save => "Kept when you press Save",
            Apply::PreviewSave => "Shows at once; Save keeps it",
        }
    }
}

/// Where a value is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// On the person's account (`settings::NAMES`), the same on every computer.
    Account,
    /// In a file on this computer (the desktop program).
    ThisComputer,
    /// In this browser only.
    ThisBrowser,
    /// On the server, for this person.
    Server,
    /// On the server, for everyone: only the owner may change it.
    ServerOwner,
    /// Nothing is kept: a button that does something.
    Action,
    /// Nothing is kept: information only.
    Info,
}

/// The value's exact place; the guard tests check it against today's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A whole account setting (a name in `settings::NAMES`).
    Account(&'static str),
    /// One part of an account setting that holds an object, e.g. ("sheets.formats", "locale").
    AccountField(&'static str, &'static str),
    /// Every account setting whose name begins with this: one row for all of them.
    AccountGroup(&'static str),
    /// A browser storage key.
    Browser(&'static str),
    /// A desktop program settings file.
    Desktop(&'static str),
    /// A server route.
    Route(&'static str),
    /// Nothing kept (actions, information, links).
    None,
}

/// How a setting is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// A tick box; ticked = the value is true.
    Tick,
    /// A tick box over an "off" switch: ticked = the stored value is false (never chosen = ticked).
    TickOff,
    /// A drop-down list.
    Choice,
    /// A few choices beside each other, one of them on.
    Parts,
    /// A colour picker (`None` = the default colour).
    Colour,
    /// A button that does something now.
    Button,
    /// A switch with more under it, drawn as a whole by its own code, label and sentence too.
    Group,
}

/// Which program shows a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// Only in the browser.
    Web,
    /// Only in the desktop program.
    Desktop,
    /// Both.
    Both,
}

impl Where {
    /// Whether something marked `self` shows in program `on` (`Web` or `Desktop`).
    pub fn shows_on(self, on: Where) -> bool {
        self == Where::Both || self == on
    }
}

/// What fills a section's right-hand pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// The section's [`Setting`] rows.
    Rows,
    /// Still drawn by the account part's old code, under its old tab label, until that section
    /// moves onto rows (card 397 slices 2-4). The account part exists only in the browser.
    Old(&'static str),
}

/// The heading of a row that several settings share: next to each other in the list, all naming the
/// same `SharedRow`, they are drawn side by side in equal columns under this one label and sentence,
/// each with its own label above its control. Search still finds each one by itself.
#[derive(Debug, PartialEq, Eq)]
pub struct SharedRow {
    pub label: &'static str,
    /// One plain sentence for all of them, shown in place of each one's own (which search reads).
    pub sentence: &'static str,
}

/// One setting.
#[derive(Debug)]
pub struct Setting {
    /// Unique; the window's test-hook target is `settings:row:<id>`.
    pub id: &'static str,
    pub label: &'static str,
    /// One plain sentence under the label; search reads it too.
    pub sentence: &'static str,
    pub control: Control,
    pub key: Key,
    pub kept: Kept,
    /// Hidden words search also matches.
    pub words: &'static [&'static str],
    /// Shown only to the server's owner.
    pub owner_only: bool,
    pub on: Where,
    /// The row it shares with its neighbours; `None` = a row of its own.
    pub row: Option<&'static SharedRow>,
}

/// One section of the left list.
#[derive(Debug)]
pub struct Section {
    /// Unique; the window's test-hook target is `settings:section:<id>`.
    pub id: &'static str,
    /// `None` = every app.
    pub app: Option<App>,
    pub title: &'static str,
    pub apply: Apply,
    /// A sentence at the top of the pane.
    pub note: Option<&'static str>,
    /// Shown only to the server's owner.
    pub owner_only: bool,
    pub body: Body,
    pub settings: &'static [Setting],
}

impl Section {
    /// The group this section is listed in when the window is opened from `here`.
    pub fn group(&self, here: App) -> Group {
        match self.app {
            None => Group::Every,
            Some(a) if a == here => Group::This,
            Some(_) => Group::Other,
        }
    }

    /// When `s` (a setting of this section) takes effect: buttons and information act at once,
    /// everything else follows the section's pill.
    pub fn apply_of(&self, s: &Setting) -> Apply {
        if matches!(s.kept, Kept::Action | Kept::Info) { Apply::Instant } else { self.apply }
    }
}

const FORMATS: &str = "sheets.formats";

const DEFAULT_FORMATS: SharedRow =
    SharedRow { label: "Default formats", sentence: "New dates, times and numbers you type get these formats; cells already formatted keep theirs." };

/// Every section of every app, in list order (each group keeps this order).
pub const SECTIONS: &[Section] = &[
    // Sheets (today's "This spreadsheet" tab, settings.rs general/updates/suggestions/style).
    Section {
        id: "sheets.formats",
        app: Some(App::Sheets),
        title: "Formats for new sheets",
        apply: Apply::Save,
        note: Some("These apply to new spreadsheets and to the one open here. Others already open keep theirs."),
        owner_only: false,
        body: Body::Rows,
        settings: &[
            Setting {
                id: "sheets.formats.locale",
                label: "Locale",
                sentence: "How typed dates are read (05/08/2026 is 5 August in the UK, May 8 in the US), and the formats below.",
                control: Control::Choice,
                key: Key::AccountField(FORMATS, "locale"),
                kept: Kept::Account,
                words: &["language", "country", "region", "dates"],
                owner_only: false,
                on: Where::Both,
                row: None,
            },
            Setting {
                id: "sheets.formats.date",
                label: "Date",
                sentence: "The format new dates you type get.",
                control: Control::Choice,
                key: Key::AccountField(FORMATS, "date"),
                kept: Kept::Account,
                words: &["day", "month", "year", "format"],
                owner_only: false,
                on: Where::Both,
                row: Some(&DEFAULT_FORMATS),
            },
            Setting {
                id: "sheets.formats.time",
                label: "Time",
                sentence: "The format new times you type get.",
                control: Control::Choice,
                key: Key::AccountField(FORMATS, "time"),
                kept: Kept::Account,
                words: &["hours", "minutes", "clock", "format"],
                owner_only: false,
                on: Where::Both,
                row: Some(&DEFAULT_FORMATS),
            },
            Setting {
                id: "sheets.formats.number",
                label: "Numbers",
                sentence: "The format new numbers you type get; Automatic keeps them as typed.",
                control: Control::Choice,
                key: Key::AccountField(FORMATS, "number"),
                kept: Kept::Account,
                words: &["decimal", "places", "format"],
                owner_only: false,
                on: Where::Both,
                row: Some(&DEFAULT_FORMATS),
            },
            Setting {
                id: "sheets.formats.separators",
                label: "Numbers are written",
                sentence: "The decimal mark and thousands separator in cells (formulas keep 1.5 and commas).",
                control: Control::Choice,
                key: Key::AccountField(FORMATS, "separators"),
                kept: Kept::Account,
                words: &["comma", "point", "decimal", "thousands", "separator"],
                owner_only: false,
                on: Where::Both,
                row: None,
            },
        ],
    },
    Section {
        id: "sheets.updates",
        app: Some(App::Sheets),
        title: "Updates",
        apply: Apply::Save,
        note: Some("Starbase connects to nothing unless you ask."),
        owner_only: false,
        body: Body::Rows,
        settings: &[
            Setting {
                id: "sheets.updates.on",
                label: "Check for updates when Starbase starts",
                sentence: "When ticked, Starbase asks GitHub for its newest release each time it starts.",
                control: Control::Tick,
                key: Key::Desktop("updates.json"),
                kept: Kept::ThisComputer,
                words: &["version", "release", "github", "upgrade"],
                owner_only: false,
                on: Where::Desktop,
                row: None,
            },
            Setting {
                id: "sheets.updates.now",
                label: "Check for updates now",
                sentence: "Asks GitHub for Starbase's newest release now.",
                control: Control::Button,
                key: Key::None,
                kept: Kept::Action,
                words: &["version", "release", "github", "upgrade"],
                owner_only: false,
                on: Where::Desktop,
                row: None,
            },
        ],
    },
    Section {
        id: "sheets.suggest",
        app: Some(App::Sheets),
        title: "Suggestions",
        apply: Apply::Instant,
        note: None,
        owner_only: false,
        body: Body::Rows,
        settings: &[
            Setting {
                id: "sheets.suggest.smartfill",
                label: "Show Smart Fill suggestions",
                sentence: "Offers to fill the rest of a column when it sees a pattern.",
                control: Control::TickOff,
                key: Key::Account("sheets.smart_suggestions_off"),
                kept: Kept::Account,
                words: &["smart fill", "pattern", "autofill"],
                owner_only: false,
                on: Where::Both,
                row: None,
            },
            Setting {
                id: "sheets.suggest.value",
                label: "Complete what I type from the column",
                sentence: "Offers the rest of a word when what you type matches a value already in the column.",
                control: Control::TickOff,
                key: Key::Account("sheets.value_complete_off"),
                kept: Kept::Account,
                words: &["autocomplete", "complete", "typing"],
                owner_only: false,
                on: Where::Both,
                row: None,
            },
            Setting {
                id: "sheets.suggest.formula",
                label: "Suggest functions and names in formulas",
                sentence: "Shows matching functions and named ranges while you type a formula.",
                control: Control::TickOff,
                key: Key::Account("sheets.formula_suggest_off"),
                kept: Kept::Account,
                words: &["function", "formula", "named range", "autocomplete"],
                owner_only: false,
                on: Where::Both,
                row: None,
            },
            Setting {
                id: "sheets.suggest.answer",
                label: "Show the answer while typing",
                sentence: "Shows what a formula gives so far, under the cell, while you type it.",
                control: Control::TickOff,
                key: Key::Account("sheets.answer_preview_off"),
                kept: Kept::Account,
                words: &["answer", "result", "preview", "formula"],
                owner_only: false,
                on: Where::Both,
                row: None,
            },
        ],
    },
    Section {
        id: "sheets.toolbar",
        app: Some(App::Sheets),
        title: "Toolbar",
        apply: Apply::PreviewSave,
        note: None,
        owner_only: false,
        body: Body::Rows,
        settings: &[Setting {
            id: "sheets.toolbar.colour",
            label: "Toolbar background",
            sentence: "The rounded bar of buttons under the menus.",
            control: Control::Colour,
            key: Key::AccountField(FORMATS, "toolbar"),
            kept: Kept::Account,
            words: &["colour", "color", "style", "look"],
            owner_only: false,
            on: Where::Both,
            row: None,
        }],
    },
    Section {
        id: "docs.editing",
        app: Some(App::Docs),
        title: "Editing",
        apply: Apply::Instant,
        note: None,
        owner_only: false,
        body: Body::Rows,
        settings: &[
            Setting {
                id: "docs.editing.synonyms",
                label: "Synonyms on double-click",
                sentence: "Double-click a word to see other words for it.",
                control: Control::TickOff,
                key: Key::Account("docs.synonyms_off"),
                kept: Kept::Account,
                words: &["thesaurus", "synonym", "other words"],
                owner_only: false,
                on: Where::Web,
                row: None,
            },
            Setting {
                id: "docs.editing.units",
                label: "Measurements",
                sentence: "Rulers, margins and sizes. The document stays the same.",
                control: Control::Parts,
                key: Key::Account("units"),
                kept: Kept::Account,
                words: &["inch", "cm", "metric", "ruler", "margin", "centimetre", "centimeter", "unit"],
                owner_only: false,
                on: Where::Web,
                row: None,
            },
            Setting {
                id: crate::corrections::ROW,
                label: "Correct while I type",
                sentence: "Only what you type from now on, in every document and on every computer.\nNot what you want? Press Ctrl+Z straight away, and what you typed is back.",
                control: Control::Group,
                key: Key::AccountGroup(crate::corrections::ACCOUNT),
                kept: Kept::Account,
                words: &["autocorrect", "quotes", "capitals", "abbreviation", "dash", "fraction", "link", "bullet", "list"],
                owner_only: false,
                on: Where::Web,
                row: None,
            },
        ],
    },
    Section {
        id: "docs.page",
        app: Some(App::Docs),
        title: "Page",
        apply: Apply::Instant,
        note: None,
        owner_only: false,
        body: Body::Rows,
        settings: &[Setting {
            id: "docs.page.dark",
            label: "Page colour in dark mode",
            sentence: "Only how pages look on your screen. Printing, downloads and other people are not affected.",
            control: Control::Parts,
            key: Key::Account("docs.page_dark"),
            kept: Kept::Account,
            words: &["white", "paper", "background", "color", "theme", "night"],
            owner_only: false,
            on: Where::Web,
            row: None,
        }],
    },
    // The account part's tabs (account.rs `settings_labels`), drawn by their old code for now.
    Section {
        id: "appearance",
        app: None,
        title: "Appearance",
        apply: Apply::PreviewSave,
        note: None,
        owner_only: false,
        body: Body::Old("Appearance"),
        settings: &[],
    },
    Section {
        id: "photos",
        app: Some(App::Photos),
        title: "Photos",
        apply: Apply::Save,
        note: None,
        owner_only: false,
        body: Body::Old("Photos"),
        settings: &[],
    },
    Section {
        id: "folders",
        app: None,
        title: "Folders",
        apply: Apply::Save,
        note: None,
        owner_only: false,
        body: Body::Old("Folders"),
        settings: &[],
    },
    Section {
        id: "backups",
        app: None,
        title: "Backups",
        apply: Apply::Save,
        note: None,
        owner_only: true,
        body: Body::Old("Backups"),
        settings: &[],
    },
];

/// One section as the left list shows it: its group and the settings this person sees.
#[derive(Debug)]
pub struct Shown {
    pub group: Group,
    pub section: &'static Section,
    pub settings: Vec<&'static Setting>,
}

/// What the window lists when opened from `here` by an owner or not, in program `on` (`Web` or
/// `Desktop`): groups in order (this app, every app, other apps), sections in catalogue order.
/// The owner and program filters happen HERE and nowhere else; search uses this list.
pub fn visible(here: App, owner: bool, on: Where) -> Vec<Shown> {
    visible_in(SECTIONS, here, owner, on)
}

/// [`visible`] over any list of sections (tests add a made-up one).
pub fn visible_in(sections: impl IntoIterator<Item = &'static Section>, here: App, owner: bool, on: Where) -> Vec<Shown> {
    let mut out = Vec::new();
    for section in sections {
        if section.owner_only && !owner {
            continue;
        }
        if matches!(section.body, Body::Old(_)) && on != Where::Web {
            continue;
        }
        let settings: Vec<&'static Setting> = section.settings.iter().filter(|s| s.on.shows_on(on)).filter(|s| owner || !s.owner_only).collect();
        if section.body == Body::Rows && settings.is_empty() {
            continue;
        }
        // No app can draw another app's rows yet: not listed and not found there (card 574).
        if section.body == Body::Rows && section.group(here) == Group::Other {
            continue;
        }
        out.push(Shown { group: section.group(here), section, settings });
    }
    out.sort_by_key(|s| s.group);
    out
}

/// The section the window opens on: the first listed (this app's first when it has one: the
/// list is in group order).
pub fn first_section(here: App, owner: bool, on: Where) -> Option<&'static str> {
    visible(here, owner, on).first().map(|s| s.section.id)
}

/// The settings whose label, sentence or hidden words hold `q` (any case), from what
/// [`visible_in`] shows this person and nothing else. Empty words find nothing.
pub fn search_in(
    sections: impl IntoIterator<Item = &'static Section>,
    here: App,
    owner: bool,
    on: Where,
    q: &str,
) -> Vec<(&'static Section, &'static Setting)> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let hit = |s: &Setting| {
        s.row.is_some_and(|r| r.label.to_lowercase().contains(&q))
            || s.label.to_lowercase().contains(&q)
            || s.sentence.to_lowercase().contains(&q)
            || s.words.iter().any(|w| w.to_lowercase().contains(&q))
    };
    visible_in(sections, here, owner, on).into_iter().flat_map(|v| v.settings.into_iter().filter(|s| hit(s)).map(move |s| (v.section, s))).collect()
}

/// [`search_in`] over the catalogue.
pub fn search(here: App, owner: bool, on: Where, q: &str) -> Vec<(&'static Section, &'static Setting)> {
    search_in(SECTIONS, here, owner, on, q)
}

/// A value chosen in the window, waiting for Save.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Bool(bool),
    /// A position in a list.
    Index(usize),
    Text(String),
    /// A colour, 0xRRGGBB (`None` = the default).
    Colour(Option<u32>),
}

/// What the Settings window remembers while it is open, shared by every part that draws it
/// (one copy in egui's memory, [`with_state`]). Choices that wait for Save stay here when another
/// section is picked, even one drawn by a different part; Save hands each to its owner once;
/// Cancel drops them all and tells every part to put its previews back.
#[derive(Clone, Debug, Default)]
pub struct SettingsState {
    /// The section shown (`None` = not chosen yet: [`first_section`]).
    pub section: Option<&'static str>,
    /// The search box's text.
    pub search: String,
    /// A setting picked in the search results: its row is scrolled into view once, when it is drawn.
    pub scroll_to: Option<&'static str>,
    /// Choices waiting for Save, one per setting id, in the order first chosen.
    pending: Vec<(&'static str, Val)>,
    /// Saved choices not yet taken by the part that keeps them.
    saved: Vec<(&'static str, Val)>,
    /// How many times Cancel was pressed (each part remembers the count it last acted on).
    cancels: u64,
    /// How many times Save was pressed (the same idea, for a part that had nothing waiting).
    saves: u64,
}

impl SettingsState {
    /// Shows section `id`. Choices waiting for Save are kept.
    pub fn select(&mut self, id: &'static str) {
        self.section = Some(id);
    }

    /// A choice for setting `id`, which takes effect as `apply` says. `Instant` gives the value
    /// straight back for the caller to keep now; anything else waits here for Save (a later choice
    /// for the same setting replaces the earlier one) and gives `None`.
    pub fn choose(&mut self, id: &'static str, apply: Apply, v: Val) -> Option<Val> {
        if apply == Apply::Instant {
            return Some(v);
        }
        match self.pending.iter_mut().find(|(p, _)| *p == id) {
            Some(slot) => slot.1 = v,
            None => self.pending.push((id, v)),
        }
        None
    }

    /// The choice waiting for Save for setting `id`, if any.
    pub fn pending(&self, id: &str) -> Option<&Val> {
        self.pending.iter().find(|(p, _)| *p == id).map(|(_, v)| v)
    }

    /// How many choices wait for Save (the footer's "N unsaved changes").
    pub fn unsaved(&self) -> usize {
        self.pending.len()
    }

    /// Save: every waiting choice is handed over (see [`SettingsState::take_saved`]).
    pub fn save(&mut self) {
        self.saves += 1;
        for (id, v) in std::mem::take(&mut self.pending) {
            match self.saved.iter_mut().find(|(p, _)| *p == id) {
                Some(slot) => slot.1 = v,
                None => self.saved.push((id, v)),
            }
        }
    }

    /// The saved choices of the settings `mine` says belong to the caller, each given once.
    pub fn take_saved(&mut self, mine: impl Fn(&str) -> bool) -> Vec<(&'static str, Val)> {
        let (taken, left): (Vec<_>, Vec<_>) = std::mem::take(&mut self.saved).into_iter().partition(|(id, _)| mine(id));
        self.saved = left;
        taken
    }

    /// Cancel: every waiting choice is dropped and every part is told (see
    /// [`SettingsState::cancelled_since`]).
    pub fn cancel(&mut self) {
        self.pending.clear();
        // A Save nobody has taken yet is not kept either: nothing cancelled is ever saved later.
        self.saved.clear();
        self.cancels += 1;
    }

    /// How many times Cancel was pressed: a part that starts now keeps this as its `seen` count, so
    /// an earlier Cancel never looks like a new one.
    pub fn cancel_count(&self) -> u64 {
        self.cancels
    }

    /// How many times Save was pressed; see [`SettingsState::cancel_count`].
    pub fn save_count(&self) -> u64 {
        self.saves
    }

    /// Takes back the choice waiting for setting `id` (the person set it back to what it was).
    pub fn forget(&mut self, id: &str) {
        self.pending.retain(|(p, _)| *p != id);
    }

    /// The ids of the settings with a choice waiting for Save.
    pub fn pending_ids(&self) -> Vec<&'static str> {
        self.pending.iter().map(|(p, _)| *p).collect()
    }

    /// A fresh window: the first section, an empty search, nothing waiting.
    pub fn open(&mut self) {
        self.section = None;
        self.search.clear();
        self.scroll_to = None;
        self.pending.clear();
        self.saved.clear();
    }

    /// Whether Cancel was pressed since this part last asked (`seen` is the part's own count).
    pub fn cancelled_since(&self, seen: &mut u64) -> bool {
        let new = self.cancels != *seen;
        *seen = self.cancels;
        new
    }
}

/// The one shared [`SettingsState`] in egui's memory. `f` must not use `ctx` itself (egui's
/// memory is held while it runs).
#[cfg(feature = "egui")]
pub fn with_state<R>(ctx: &egui::Context, f: impl FnOnce(&mut SettingsState) -> R) -> R {
    ctx.data_mut(|m| f(m.get_temp_mut_or_default::<SettingsState>(egui::Id::unique("starbase_settings_state"))))
}

#[cfg(all(test, feature = "settings"))]
#[path = "settings_catalogue_tests.rs"]
mod tests;

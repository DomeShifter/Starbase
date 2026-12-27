//! Card 397 slice 1a: the catalogue's guard tests (plan-397 guards 1-4), today's Sheets
//! settings as one truth table (rows 1-12: same key, same default, same apply mode as the code in
//! `starsheets/app/src/settings.rs` and `settings_view.rs`), and the shared window state.
use super::*;
use crate::settings::NAMES;
use crate::settings_view::{FORMATS_KEY, FORMULA_OFF_KEY, KEYS, SMART_OFF_KEY, VALUE_OFF_KEY, formats_default, name_for, spell_default};
use serde_json::Value;

/// Account names the window does not show (yet), each with why. Guard 1: every name in
/// `settings::NAMES` is here or in exactly one setting's key, never both.
const NOT_IN_SETTINGS: &[(&str, &str)] = &[
    ("scheme", "Appearance: still drawn by the account part (card 397 slice 2)"),
    ("spell", "Spelling: still drawn by Sheets' own part (card 397 slice 2)"),
    ("compact", "a quick view switch: stays in the menus"),
    ("drive.view", "a Drive view switch: stays in Drive"),
    ("drive.sort", "a Drive view switch: stays in Drive"),
    ("drive.group", "a Drive view switch: stays in Drive"),
    ("drive.hidden_columns", "a Drive view switch: stays in Drive"),
    ("drive.grid", "a Drive view switch: stays in Drive"),
    ("drive.tree_scope", "a Drive view switch: stays in Drive"),
    ("photos.order", "a Photos view switch: stays in Photos"),
    ("docs.flags", "Docs' View switches: stay in View"),
    ("docs.my_styles", "Docs' lasting choice: moves in at card 397 slice 7"),
    ("docs.recent_characters", "what was used last, not a choice: shown in Insert > Special characters"),
    ("docs.recent_emoji", "what was used last, not a choice: shown in Insert > Emoji"),
    ("docs.emoji_tone", "chosen where it is used: beside the search of Insert > Emoji"),
    ("photos.on", "not read by any app code"),
    ("sheets.custom_colours", "not read by any app code"),
    ("sheets.formula_help_open", "the arrow in Sheets' formula help box: remembered as it was left"),
    ("clipboard.explain_off", "not read by any app code"),
    ("author_name", "not read by any app code"),
];

/// Today's account tab labels (`starsheets/app/src/account.rs` `settings_labels(true)`).
const ACCOUNT_TABS: &[&str] = &["Appearance", "Photos", "Folders", "Backups"];

fn all_settings() -> impl Iterator<Item = (&'static Section, &'static Setting)> {
    SECTIONS.iter().flat_map(|sec| sec.settings.iter().map(move |s| (sec, s)))
}

fn account_name(k: Key) -> Option<&'static str> {
    match k {
        Key::Account(n) | Key::AccountField(n, _) => Some(n),
        _ => None,
    }
}

/// The default object of an account setting kept as parts.
fn parts_default(name: &str) -> Option<Value> {
    match name {
        "sheets.formats" => Some(formats_default()),
        "spell" => Some(spell_default()),
        _ => None,
    }
}

#[test]
fn every_account_name_is_in_exactly_one_place() {
    for (name, _) in NAMES {
        let whole = all_settings()
            .filter(|(_, s)| match s.key {
                Key::Account(n) => n == *name,
                Key::AccountGroup(start) => name.starts_with(start),
                _ => false,
            })
            .count();
        let parts: Vec<&str> = all_settings()
            .filter_map(|(_, s)| match s.key {
                Key::AccountField(n, f) if n == *name => Some(f),
                _ => None,
            })
            .collect();
        let left_out = NOT_IN_SETTINGS.iter().filter(|(n, _)| n == name).count();
        assert!(whole <= 1, "{name}: in {whole} settings");
        assert!(whole == 0 || parts.is_empty(), "{name}: both whole and in parts");
        for (i, f) in parts.iter().enumerate() {
            assert!(!parts[..i].contains(f), "{name}.{f}: twice");
        }
        if !parts.is_empty() {
            // A setting kept as parts: every part of its default has exactly one row (none lost).
            let d = parts_default(name).unwrap_or_else(|| panic!("{name}: kept in parts but has no known default object"));
            let mut want: Vec<&str> = d.as_object().unwrap().keys().map(String::as_str).collect();
            let mut got = parts.clone();
            want.sort();
            got.sort();
            assert_eq!(got, want, "{name}: every part shown once");
        }
        let shown = whole + usize::from(!parts.is_empty());
        assert_eq!(shown + left_out, 1, "{name}: shown {shown} times, listed as left out {left_out} times");
    }
    for (n, why) in NOT_IN_SETTINGS {
        assert!(crate::settings::known(n), "{n} is left out ({why}) but is not an account setting");
    }
    for (key, name) in KEYS {
        assert!(crate::settings::known(name), "browser key {key} names {name}, not an account setting");
    }
}

#[test]
fn every_entry_has_a_sentence() {
    for (sec, s) in all_settings() {
        assert!(!s.label.trim().is_empty(), "{}: no label", s.id);
        assert!(s.sentence.ends_with('.'), "{}: the sentence must end with a full stop", s.id);
        assert!(s.sentence.chars().count() <= 160, "{}: sentence over 160 characters", s.id);
        assert!(s.sentence.len() > 10, "{}: sentence too short", s.id);
        let says_browser = [s.label, s.sentence, sec.note.unwrap_or("")].iter().any(|t| t.contains("in this browser"));
        assert!(!says_browser || s.kept == Kept::ThisBrowser, "{}: says 'in this browser' but is kept {:?}", s.id, s.kept);
    }
    for sec in SECTIONS {
        assert!(!sec.title.trim().is_empty(), "{}: no title", sec.id);
        if let Some(n) = sec.note {
            assert!(n.ends_with('.') && !n.contains("in this browser"), "{}: note {n:?}", sec.id);
        }
    }
}

#[test]
fn ids_unique_labels_unique_within_a_section_and_no_empty_section_shown() {
    let mut ids: Vec<&str> = SECTIONS.iter().map(|s| s.id).collect();
    ids.extend(all_settings().map(|(_, s)| s.id));
    for (i, id) in ids.iter().enumerate() {
        assert!(!ids[..i].contains(id), "id {id} used twice");
    }
    for sec in SECTIONS {
        for (i, s) in sec.settings.iter().enumerate() {
            assert!(!sec.settings[..i].iter().any(|p| p.label == s.label), "{}: label {:?} twice", sec.id, s.label);
            assert!(s.id.starts_with(&format!("{}.", sec.id)), "{} is not named after its section {}", s.id, sec.id);
        }
        match sec.body {
            Body::Rows => assert!(!sec.settings.is_empty(), "{}: a section of rows with no rows", sec.id),
            Body::Old(tab) => {
                assert!(ACCOUNT_TABS.contains(&tab), "{}: {tab:?} is not one of today's account tabs", sec.id);
                assert!(sec.settings.is_empty(), "{}: drawn by old code, so it holds no rows yet", sec.id);
            }
        }
    }
    // Every account tab of today is still listed (none lost in the move).
    for tab in ACCOUNT_TABS {
        assert!(SECTIONS.iter().any(|s| s.body == Body::Old(tab)), "account tab {tab} not listed");
    }
    for here in [App::Sheets, App::Docs, App::Slides, App::Photos, App::Drive] {
        for owner in [false, true] {
            for on in [Where::Web, Where::Desktop] {
                for v in visible(here, owner, on) {
                    assert!(v.section.body != Body::Rows || !v.settings.is_empty(), "{here:?}: empty {} shown", v.section.id);
                }
            }
        }
    }
}

#[test]
fn kept_matches_key() {
    for (sec, s) in all_settings() {
        match s.key {
            Key::Account(n) => {
                assert_eq!(s.kept, Kept::Account, "{}", s.id);
                assert!(crate::settings::known(n), "{}: {n} is not an account setting", s.id);
                assert!(parts_default(n).is_none(), "{}: {n} is kept in parts: name the part", s.id);
            }
            Key::AccountGroup(start) => {
                assert_eq!(s.kept, Kept::Account, "{}", s.id);
                assert!(NAMES.iter().any(|(n, _)| n.starts_with(start)), "{}: no account setting begins with {start}", s.id);
            }
            Key::AccountField(n, f) => {
                assert_eq!(s.kept, Kept::Account, "{}", s.id);
                assert!(crate::settings::known(n), "{}: {n} is not an account setting", s.id);
                let d = parts_default(n).unwrap_or_else(|| panic!("{}: {n} is not kept in parts", s.id));
                assert!(d.get(f).is_some(), "{}: {n} has no part {f}", s.id);
            }
            Key::Browser(_) => assert_eq!(s.kept, Kept::ThisBrowser, "{}", s.id),
            Key::Desktop(_) => {
                assert_eq!(s.kept, Kept::ThisComputer, "{}", s.id);
                assert_eq!(s.on, Where::Desktop, "{}: a desktop file setting shows only in the desktop program", s.id);
            }
            Key::Route(_) => assert!(matches!(s.kept, Kept::Server | Kept::ServerOwner), "{}", s.id),
            Key::None => assert!(matches!(s.kept, Kept::Action | Kept::Info), "{}", s.id),
        }
        if s.kept == Kept::ServerOwner {
            assert!(s.owner_only || sec.owner_only, "{}: kept for everyone, so owner only", s.id);
        }
        if s.control == Control::TickOff {
            let n = account_name(s.key).unwrap_or("");
            assert!(n.ends_with("_off"), "{}: a TickOff row must keep an \"off\" switch, not {n}", s.id);
        }
    }
}

/// One row of plan-397's truth table, as today's code has it.
struct Row {
    id: &'static str,
    section: &'static str,
    label: &'static str,
    key: Key,
    kept: Kept,
    apply: Apply,
    /// The value when nothing is chosen, as JSON (`null` for an "off" switch = never chosen = on).
    default: &'static str,
}

const TRUTH: &[Row] = &[
    // settings.rs general_tab: Locale, Date, Time, Numbers, Numbers are written; drafted, kept at Save.
    Row {
        id: "sheets.formats.locale",
        section: "sheets.formats",
        label: "Locale",
        key: Key::AccountField("sheets.formats", "locale"),
        kept: Kept::Account,
        apply: Apply::Save,
        default: "0",
    },
    Row {
        id: "sheets.formats.date",
        section: "sheets.formats",
        label: "Date",
        key: Key::AccountField("sheets.formats", "date"),
        kept: Kept::Account,
        apply: Apply::Save,
        default: "\"dd/mm/yyyy\"",
    },
    Row {
        id: "sheets.formats.time",
        section: "sheets.formats",
        label: "Time",
        key: Key::AccountField("sheets.formats", "time"),
        kept: Kept::Account,
        apply: Apply::Save,
        default: "\"hh:mm:ss\"",
    },
    Row {
        id: "sheets.formats.number",
        section: "sheets.formats",
        label: "Numbers",
        key: Key::AccountField("sheets.formats", "number"),
        kept: Kept::Account,
        apply: Apply::Save,
        default: "\"\"",
    },
    Row {
        id: "sheets.formats.separators",
        section: "sheets.formats",
        label: "Numbers are written",
        key: Key::AccountField("sheets.formats", "separators"),
        kept: Kept::Account,
        apply: Apply::Save,
        default: "0",
    },
    // settings.rs updates_section (desktop): the tick is kept at Save, "now" acts at once.
    Row {
        id: "sheets.updates.on",
        section: "sheets.updates",
        label: "Check for updates when Starbase starts",
        key: Key::Desktop("updates.json"),
        kept: Kept::ThisComputer,
        apply: Apply::Save,
        default: "false",
    },
    Row {
        id: "sheets.updates.now",
        section: "sheets.updates",
        label: "Check for updates now",
        key: Key::None,
        kept: Kept::Action,
        apply: Apply::Instant,
        default: "null",
    },
    // settings.rs suggestions_tab: each applies straight away (Cancel doesn't undo it).
    Row {
        id: "sheets.suggest.smartfill",
        section: "sheets.suggest",
        label: "Show Smart Fill suggestions",
        key: Key::Account("sheets.smart_suggestions_off"),
        kept: Kept::Account,
        apply: Apply::Instant,
        default: "null",
    },
    Row {
        id: "sheets.suggest.value",
        section: "sheets.suggest",
        label: "Complete what I type from the column",
        key: Key::Account("sheets.value_complete_off"),
        kept: Kept::Account,
        apply: Apply::Instant,
        default: "null",
    },
    Row {
        id: "sheets.suggest.formula",
        section: "sheets.suggest",
        label: "Suggest functions and names in formulas",
        key: Key::Account("sheets.formula_suggest_off"),
        kept: Kept::Account,
        apply: Apply::Instant,
        default: "null",
    },
    Row {
        id: "sheets.suggest.answer",
        section: "sheets.suggest",
        label: "Show the answer while typing",
        key: Key::Account("sheets.answer_preview_off"),
        kept: Kept::Account,
        apply: Apply::Instant,
        default: "null",
    },
    // settings.rs style_tab: shows at once (apply_style each frame), Save keeps it, Cancel puts it back.
    Row {
        id: "sheets.toolbar.colour",
        section: "sheets.toolbar",
        label: "Toolbar background",
        key: Key::AccountField("sheets.formats", "toolbar"),
        kept: Kept::Account,
        apply: Apply::PreviewSave,
        default: "null",
    },
];

#[test]
fn truth_table_rows_1_to_12_match_todays_sheets_settings() {
    // Today's browser keys still name the same account settings.
    assert_eq!(name_for(FORMATS_KEY), Some("sheets.formats"));
    assert_eq!(name_for(SMART_OFF_KEY), Some("sheets.smart_suggestions_off"));
    assert_eq!(name_for(VALUE_OFF_KEY), Some("sheets.value_complete_off"));
    assert_eq!(name_for(FORMULA_OFF_KEY), Some("sheets.formula_suggest_off"));
    let sheets_rows: Vec<&str> = SECTIONS.iter().filter(|s| s.app == Some(App::Sheets)).flat_map(|s| s.settings.iter().map(|x| x.id)).collect();
    assert_eq!(sheets_rows, TRUTH.iter().map(|r| r.id).collect::<Vec<_>>(), "Sheets' rows are exactly rows 1-12, in order");
    for r in TRUTH {
        let default: Value = serde_json::from_str(r.default).expect("a default is JSON");
        let (sec, s) = all_settings().find(|(_, s)| s.id == r.id).unwrap_or_else(|| panic!("row {} missing", r.id));
        assert_eq!(sec.id, r.section, "{}: section", r.id);
        assert_eq!(s.label, r.label, "{}: label", r.id);
        assert_eq!(s.key, r.key, "{}: key", r.id);
        assert_eq!(s.kept, r.kept, "{}: kept", r.id);
        assert_eq!(sec.apply_of(s), r.apply, "{}: apply", r.id);
        match s.key {
            // Today's `formats_default()` (= Sheets' `Prefs::default()`, pinned by its own test).
            Key::AccountField("sheets.formats", f) => assert_eq!(formats_default()[f], default, "{}: default", r.id),
            Key::Account(n) if n.ends_with("_off") => {
                // Never chosen (null) = on: the box shows ticked over an "off" switch.
                assert_eq!(s.control, Control::TickOff, "{}: shown ticked when the switch is off", r.id);
                assert_eq!(default, Value::Null, "{}", r.id);
            }
            Key::Desktop(_) => assert_eq!(default, Value::Bool(false), "{}: off unless ticked (docs/privacy.md)", r.id),
            _ => {}
        }
    }
}

#[test]
fn sheets_opens_on_formats_and_lists_suggestions_in_its_own_group() {
    assert_eq!(first_section(App::Sheets, false, Where::Web), Some("sheets.formats"));
    assert_eq!(first_section(App::Docs, false, Where::Web), Some("docs.editing"));
    // Drive has no own sections yet: the first Every app section.
    assert_eq!(first_section(App::Drive, false, Where::Web), Some("appearance"));
    assert_eq!(first_section(App::Photos, false, Where::Web), Some("photos"));
    let web: Vec<(Group, &str)> = visible(App::Sheets, false, Where::Web).iter().map(|v| (v.group, v.section.id)).collect();
    assert_eq!(
        web,
        [
            (Group::This, "sheets.formats"),
            (Group::This, "sheets.suggest"),
            (Group::This, "sheets.toolbar"),
            (Group::Every, "appearance"),
            (Group::Every, "folders"),
            (Group::Other, "photos"),
        ],
        "a member in the browser: no Updates (desktop only), no Backups (owner only)"
    );
    let owner: Vec<&str> = visible(App::Sheets, true, Where::Web).iter().map(|v| v.section.id).collect();
    assert!(owner.contains(&"backups"), "the owner sees Backups");
    // The desktop program has no account: only Sheets' own sections, Updates included.
    let desk: Vec<&str> = visible(App::Sheets, true, Where::Desktop).iter().map(|v| v.section.id).collect();
    assert_eq!(desk, ["sheets.formats", "sheets.updates", "sheets.suggest", "sheets.toolbar"]);
    // Nobody lists rows that belong to another app: it could not draw them (card 574).
    for here in [App::Sheets, App::Docs, App::Slides, App::Photos, App::Drive] {
        assert!(visible(here, true, Where::Web).iter().all(|v| v.group != Group::Other || v.section.body != Body::Rows), "{here:?}");
    }
}

#[test]
fn a_member_never_sees_or_finds_owner_only_entries() {
    for here in [App::Sheets, App::Docs, App::Slides, App::Photos, App::Drive] {
        for v in visible(here, false, Where::Web) {
            assert!(!v.section.owner_only && v.settings.iter().all(|s| !s.owner_only), "{here:?}: {} shown to a member", v.section.id);
        }
        for q in ["backup", "Backups", "owner"] {
            assert!(search(here, false, Where::Web, q).iter().all(|(sec, s)| !sec.owner_only && !s.owner_only));
        }
    }
}

/// A made-up future setting: one entry and nothing else.
static EXTRA: Section = Section {
    id: "sheets.edit",
    app: Some(App::Sheets),
    title: "Editing",
    apply: Apply::Save,
    note: None,
    owner_only: false,
    body: Body::Rows,
    settings: &[
        Setting {
            id: "sheets.edit.enter_down",
            label: "Move down after Enter",
            sentence: "Where the selection goes when you press Enter.",
            control: Control::Choice,
            key: Key::Account("sheets.enter_move"),
            kept: Kept::Account,
            words: &["return", "cursor"],
            owner_only: false,
            on: Where::Both,
            row: None,
        },
        Setting {
            // An owner-only row inside a section everyone sees: only the owner sees or finds it.
            id: "sheets.edit.shared_start",
            label: "Starting sheet for everyone",
            sentence: "The sheet new spreadsheets on this server start from.",
            control: Control::Choice,
            key: Key::Route("api/sheets/start"),
            kept: Kept::ServerOwner,
            words: &["template"],
            owner_only: true,
            on: Where::Both,
            row: None,
        },
    ],
};

#[test]
fn a_new_entry_appears_is_found_by_search_and_is_saved() {
    let with_extra = || SECTIONS.iter().chain(std::iter::once(&EXTRA));
    let shown = visible_in(with_extra(), App::Sheets, false, Where::Web);
    let row = shown.iter().find(|v| v.section.id == "sheets.edit").expect("the new section is listed");
    assert_eq!(row.group, Group::This);
    assert_eq!(row.settings.iter().map(|s| s.id).collect::<Vec<_>>(), ["sheets.edit.enter_down"]);
    // Found by its hidden word, its label and its sentence, any case.
    for q in ["RETURN", "move down", "selection goes"] {
        let hits: Vec<&str> = search_in(with_extra(), App::Sheets, false, Where::Web, q).iter().map(|(_, s)| s.id).collect();
        assert_eq!(hits, ["sheets.edit.enter_down"], "search {q:?}");
    }
    assert!(search_in(with_extra(), App::Sheets, false, Where::Web, "  ").is_empty(), "empty words find nothing");
    assert!(search(App::Sheets, false, Where::Web, "return").is_empty(), "not in the real catalogue");
    // The owner-only row: the owner sees and finds it, a member neither.
    let owner = visible_in(with_extra(), App::Sheets, true, Where::Web);
    let ids: Vec<&str> = owner.iter().find(|v| v.section.id == "sheets.edit").unwrap().settings.iter().map(|s| s.id).collect();
    assert_eq!(ids, ["sheets.edit.enter_down", "sheets.edit.shared_start"]);
    assert_eq!(search_in(with_extra(), App::Sheets, true, Where::Web, "template").len(), 1, "the owner finds it");
    assert!(search_in(with_extra(), App::Sheets, false, Where::Web, "template").is_empty(), "a member does not");
    // Chosen, kept across a section change, saved once.
    let mut st = SettingsState::default();
    let s = row.settings[0];
    assert_eq!(st.choose(s.id, row.section.apply_of(s), Val::Index(1)), None, "waits for Save");
    st.select("appearance");
    st.save();
    assert_eq!(st.take_saved(|id| id.starts_with("sheets.")), [("sheets.edit.enter_down", Val::Index(1))]);
    assert!(st.take_saved(|_| true).is_empty(), "given once");
}

#[test]
fn choices_waiting_for_save_survive_a_section_change() {
    let mut st = SettingsState::default();
    st.select("sheets.formats");
    assert_eq!(st.choose("sheets.formats.locale", Apply::Save, Val::Index(3)), None);
    assert_eq!(st.choose("sheets.toolbar.colour", Apply::PreviewSave, Val::Colour(Some(0x112233))), None);
    // To a section drawn by the account part and back.
    st.select("appearance");
    st.select("sheets.formats");
    assert_eq!(st.section, Some("sheets.formats"));
    assert_eq!(st.pending("sheets.formats.locale"), Some(&Val::Index(3)));
    assert_eq!(st.pending("sheets.toolbar.colour"), Some(&Val::Colour(Some(0x112233))));
    assert_eq!(st.unsaved(), 2);
    // A second choice for the same setting replaces the first.
    st.choose("sheets.formats.locale", Apply::Save, Val::Index(5));
    assert_eq!(st.unsaved(), 2);
    assert_eq!(st.pending("sheets.formats.locale"), Some(&Val::Index(5)));
}

#[test]
fn instant_choices_are_given_straight_back() {
    let mut st = SettingsState::default();
    assert_eq!(st.choose("sheets.suggest.smartfill", Apply::Instant, Val::Bool(true)), Some(Val::Bool(true)));
    assert_eq!(st.unsaved(), 0);
    assert_eq!(st.pending("sheets.suggest.smartfill"), None);
}

#[test]
fn cancel_drops_every_waiting_choice_and_tells_every_part() {
    let mut st = SettingsState::default();
    let (mut sheets_seen, mut account_seen) = (0, 0);
    assert!(!st.cancelled_since(&mut sheets_seen));
    st.choose("sheets.formats.date", Apply::Save, Val::Text("yyyy-mm-dd".into()));
    st.cancel();
    assert_eq!(st.unsaved(), 0);
    assert_eq!(st.pending("sheets.formats.date"), None);
    st.save();
    assert!(st.take_saved(|_| true).is_empty(), "nothing cancelled is saved");
    // Both parts hear it, each once.
    assert!(st.cancelled_since(&mut sheets_seen));
    assert!(st.cancelled_since(&mut account_seen));
    assert!(!st.cancelled_since(&mut sheets_seen));
}

#[test]
fn cancel_after_save_drops_a_choice_nobody_took_and_counts() {
    let mut st = SettingsState::default();
    assert_eq!(st.cancel_count(), 0);
    st.choose("appearance.scheme", Apply::PreviewSave, Val::Text("dark".into()));
    st.save();
    // The account part has not taken its saved choice yet; Cancel must not leave it to be applied later.
    st.cancel();
    assert!(st.take_saved(|_| true).is_empty(), "a cancelled Save is not kept");
    assert_eq!(st.cancel_count(), 1);
    st.cancel();
    assert_eq!(st.cancel_count(), 2);
}

#[test]
fn save_gives_each_part_its_own_choices_once() {
    let mut st = SettingsState::default();
    st.choose("sheets.formats.locale", Apply::Save, Val::Index(2));
    st.choose("appearance.scheme", Apply::PreviewSave, Val::Text("dark".into()));
    st.save();
    assert_eq!(st.unsaved(), 0);
    let sheets = st.take_saved(|id| id.starts_with("sheets."));
    assert_eq!(sheets, [("sheets.formats.locale", Val::Index(2))]);
    assert!(st.take_saved(|id| id.starts_with("sheets.")).is_empty(), "Sheets' part takes its choice once");
    assert_eq!(st.take_saved(|id| id.starts_with("appearance.")), [("appearance.scheme", Val::Text("dark".into()))]);
    assert!(st.take_saved(|_| true).is_empty());
}

/// Date, Time and Numbers share one row of the Formats section (mockup 1), and search still finds
/// each one by itself, and all three by the row's name.
#[test]
fn s397c_the_three_default_formats_share_a_row_and_are_found_one_by_one() {
    let sec = SECTIONS.iter().find(|s| s.id == "sheets.formats").unwrap();
    let shared: Vec<_> = sec.settings.iter().map(|s| (s.label, s.row.map(|r| r.label))).collect();
    let row = Some("Default formats");
    assert_eq!(shared, [("Locale", None), ("Date", row), ("Time", row), ("Numbers", row), ("Numbers are written", None)]);
    let found = |q: &str| search(App::Sheets, false, Where::Web, q).iter().map(|(_, s)| s.id).collect::<Vec<_>>();
    assert_eq!(found("month"), ["sheets.formats.date"]);
    assert_eq!(found("clock"), ["sheets.formats.time"]);
    assert_eq!(found("new numbers"), ["sheets.formats.number"]);
    assert_eq!(found("default formats"), ["sheets.formats.date", "sheets.formats.time", "sheets.formats.number"]);
}

/// A shared row is written like any other: a label and one full sentence, and the settings that
/// share it stand next to each other (apart, they would be drawn as two rows with one name).
#[test]
fn s397c_shared_rows_have_a_sentence_and_their_settings_are_neighbours() {
    for sec in SECTIONS {
        let rows: Vec<_> = sec.settings.iter().map(|s| s.row).collect();
        for r in rows.iter().flatten() {
            assert!(!r.label.trim().is_empty() && r.sentence.ends_with('.') && r.sentence.chars().count() <= 160, "{}: {r:?}", sec.id);
            let runs = rows.chunk_by(|a, b| a == b).filter(|c| c[0] == Some(*r)).collect::<Vec<_>>();
            assert_eq!(runs.len(), 1, "{}: {:?} is in one place", sec.id, r.label);
            assert!(runs[0].len() > 1, "{}: {:?} is shared by at least two", sec.id, r.label);
        }
    }
}

/// Card 510: Backups is kept by the window's Save, like the other sections.
#[test]
fn s510_backups_is_kept_by_the_windows_save() {
    let b = SECTIONS.iter().find(|s| s.id == "backups").expect("Backups");
    assert_eq!(b.apply.pill(), "Kept when you press Save");
}

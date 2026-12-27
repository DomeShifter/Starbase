//! Settings that follow your account (card 142): the fixed list of names, what each may hold,
//! the size limits and the merge rule. No egui and no I/O: the server checks every save with
//! these rules (slice 1) and the apps' local copy uses the same ones (slice 2), so the two can
//! never disagree about what is allowed.
//!
//! On the account the settings live as one object, `{name: {"v": value, "t": millis}}`. `t` is
//! when the value was chosen (the server's clock; a browser's own time is only believed when it
//! is earlier than the moment the server got it). Per name, the later `t` wins and a tie keeps
//! what is stored, so two computers changing different settings never undo each other. A reset
//! to the default is stored as `"v": null` with its time, so another computer's older value
//! cannot bring the old choice back.

use serde_json::{Map, Value};

/// Most bytes a saved settings object may take (written as JSON).
pub const MAX_AREA_BYTES: usize = 16 * 1024;
/// Most bytes one save request may carry.
pub const MAX_POST_BYTES: usize = 8 * 1024;
/// Most bytes one setting's value may take (written as JSON).
pub const MAX_VALUE_BYTES: usize = 1024;
/// Docs' default styles (`docs.my_styles`, nine paragraph styles) may take more, still well
/// inside one save request ([`MAX_POST_BYTES`]) and the area ([`MAX_AREA_BYTES`]).
pub const MAX_STYLES_BYTES: usize = 6 * 1024;
/// Docs' own paragraph styles, by WordCraft's style ids (Docs' `mystyles::DOCS_STYLES`).
pub const DOCS_STYLES: &[&str] = &["Normal", "Title", "Subtitle", "Heading1", "Heading2", "Heading3", "Heading4", "Heading5", "Heading6"];
/// Docs' View switches kept in `docs.flags`, in the order they are written (Docs' `Flags`).
pub const DOCS_FLAGS: &[&str] = &["words", "pages1", "pages2", "commentsHide", "commentsMinimise", "commentsSideBar"];
/// Longest setting name.
pub const MAX_NAME_LEN: usize = 40;
/// How many locales and number styles Sheets offers (its LOCALES and SEPARATORS lists; a test
/// there keeps them equal): `sheets.formats` keeps only an index below these.
pub const FORMATS_LOCALES: u64 = 12;
pub const FORMATS_SEPARATORS: u64 = 4;

/// The kinds of page Drive keeps a Group by choice for, and the words of `drive.group` for them
/// ("folders=date,sheet=owner"). Also those that get their Group by later: a setting's form is not
/// to change under an older page that is still open.
pub const GROUP_PLACES: [&str; 10] = ["folders", "sheet", "doc", "slides", "board", "starred", "search", "shared", "recent", "bin"];

/// "place=choice" parts with commas between them, each place at most once; "" = nothing chosen.
fn group_rule(v: &Value) -> bool {
    let Some(s) = v.as_str() else { return false };
    let mut seen = Vec::new();
    s.is_empty()
        || s.split(',').all(|part| {
            part.split_once('=').is_some_and(|(place, by)| {
                let first = !seen.contains(&place);
                seen.push(place);
                first && GROUP_PLACES.contains(&place) && crate::group::GroupBy::from_word(by).is_some()
            })
        })
}

/// What was used last, newest first, each once: the codes of its characters (at most `most`), "2013 3C7+B2".
fn recent_codes(v: &Value, most: usize) -> bool {
    v.as_str().is_some_and(|s| {
        let one =
            |w: &str| w.split('+').count() <= most && w.split('+').all(|c| u32::from_str_radix(c, 16).is_ok_and(|n| char::from_u32(n).is_some()));
        let w: Vec<&str> = s.split(' ').collect();
        w.len() <= 18 && w.iter().all(|x| one(x)) && w.iter().enumerate().all(|(i, x)| !w[..i].contains(x))
    })
}

/// What a value must look like for one setting.
pub type Rule = fn(&Value) -> bool;

/// Every setting that follows the account, and what its value must look like. Anything else is
/// refused: a changed browser cannot store other data on the account. Choices about this screen
/// or this computer (side panel, column widths, recent albums...) are deliberately not here.
pub const NAMES: &[(&str, Rule)] = &[
    // Colour scheme (card 121).
    ("scheme", |v| one_of(v, &["system", "light", "dark"])),
    // Card 627: the unit lengths are shown in (units.rs). Docs uses it; no app in the name.
    ("units", |v| one_of(v, &["auto", "cm", "in"])),
    // Card 627: what is corrected while typing (corrections.rs): the switch over all, and each tick.
    ("corrections.on", Value::is_boolean),
    ("corrections.quotes", Value::is_boolean),
    ("corrections.sentences", Value::is_boolean),
    ("corrections.words", Value::is_boolean),
    ("corrections.dashes", Value::is_boolean),
    ("corrections.fractions", Value::is_boolean),
    ("corrections.links", Value::is_boolean),
    ("corrections.lists", Value::is_boolean),
    ("corrections.two_capitals", Value::is_boolean),
    ("corrections.caps_lock", Value::is_boolean),
    ("corrections.days", Value::is_boolean),
    ("corrections.raised", Value::is_boolean),
    ("corrections.lines", Value::is_boolean),
    ("corrections.emphasis", Value::is_boolean),
    ("corrections.full_stop", Value::is_boolean),
    // Compact mode, one for every app.
    ("compact", Value::is_boolean),
    // Drive: list or grid; sort (3 digits: by, descending, folders mixed); Group by; list columns hidden;
    // grid cards (previews 0/1, dates 0/1, size 0-2); folder tree scope.
    ("drive.view", |v| one_of(v, &["list", "grid"])),
    ("drive.sort", |v| v.as_str().is_some_and(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))),
    ("drive.group", group_rule),
    ("drive.hidden_columns", |v| words_from(v, &["owner", "modified", "type", "size"])),
    ("drive.grid", |v| v.as_str().is_some_and(|s| matches!(s.as_bytes(), [a, b, c] if b"01".contains(a) && b"01".contains(b) && b"012".contains(c)))),
    ("drive.tree_scope", |v| one_of(v, &["this", "all"])),
    // Photos: shown in Drive, and newest or oldest first.
    ("photos.on", Value::is_boolean),
    ("photos.order", |v| one_of(v, &["new", "old"])),
    // Spelling across Sheets, Docs and Slides: {"on": bool, "lang": a code of the languages' table, "grammar": bool}.
    ("spell", |v| {
        v.as_object().is_some_and(|o| {
            o.iter().all(|(k, x)| match k.as_str() {
                "on" | "grammar" => x.is_boolean(),
                "lang" => starbase_spell::Language::all().iter().any(|l| x == l.code()),
                _ => false,
            })
        })
    }),
    // Sheets' default formats for new sheets (card 142 slice 7a, Settings > This spreadsheet):
    // {"locale", "separators": table indexes; "date", "time", "number": format codes; "toolbar":
    // null or 0xRRGGBB}. Only real indexes are kept (the app reads anything else as the default).
    ("sheets.formats", |v| {
        v.as_object().is_some_and(|o| {
            o.iter().all(|(k, x)| match k.as_str() {
                "locale" => x.as_u64().is_some_and(|n| n < FORMATS_LOCALES),
                "separators" => x.as_u64().is_some_and(|n| n < FORMATS_SEPARATORS),
                "date" | "time" | "number" => {
                    x.as_str().is_some_and(|s| s.chars().count() <= 40 && !s.chars().any(|c| c.is_control() || invisible(c)))
                }
                "toolbar" => x.is_null() || x.as_u64().is_some_and(|n| n <= 0xFF_FFFF),
                _ => false,
            })
        })
    }),
    // Small "off" switches and the custom colours picked in Sheets.
    ("sheets.smart_suggestions_off", Value::is_boolean),
    // Card 392 slice 2: completing a value from the column, and the function list in formulas.
    ("sheets.value_complete_off", Value::is_boolean),
    ("sheets.formula_suggest_off", Value::is_boolean),
    // Card 642: the answer so far while a formula is typed, and whether its help box is open.
    ("sheets.answer_preview_off", Value::is_boolean),
    ("sheets.formula_help_open", Value::is_boolean),
    ("sheets.custom_colours", |v| v.as_array().is_some_and(|a| a.len() <= 32 && a.iter().all(hex_colour))),
    ("clipboard.explain_off", Value::is_boolean),
    ("docs.synonyms_off", Value::is_boolean),
    // Card 638: how Docs' pages look in dark mode (page_dark.rs).
    ("docs.page_dark", |v| one_of(v, &["dark", "white"]) || hex_colour(v)),
    // Docs (card 142 slice 7b): my default styles for NEW documents (Format › Paragraph styles ›
    // Options), the styles as Docs writes them: Docs' own ids only, each once. And the View
    // switches: details bar, pages side by side (one choice), comments (one choice), as words.
    ("docs.my_styles", |v| {
        v.as_array().is_some_and(|a| {
            !a.is_empty()
                && a.iter().all(|s| s.as_object().is_some_and(|o| o.get("id").and_then(Value::as_str).is_some_and(|id| DOCS_STYLES.contains(&id))))
                && a.iter().enumerate().all(|(i, s)| !a[..i].iter().any(|p| p["id"] == s["id"]))
        })
    }),
    ("docs.flags", |v| {
        v.as_str().is_some_and(|s| {
            let w: Vec<&str> = s.split(',').filter(|w| !w.is_empty()).collect();
            let one = |p: &str| w.iter().filter(|x| x.starts_with(p)).count() <= 1;
            w.iter().all(|x| DOCS_FLAGS.contains(x)) && one("pages") && one("comments") && one("words")
        })
    }),
    // The last used special characters (card 626), newest first, by their codes: "2013 3C7+B2".
    ("docs.recent_characters", |v| recent_codes(v, 4)),
    // The same for its emoji (card 625): a family is one sign of up to eight characters.
    ("docs.recent_emoji", |v| recent_codes(v, 8)),
    // The skin tone of the emoji in the panel: "0" is yellow, then "1" to "5", light to dark.
    ("docs.emoji_tone", |v| v.as_str().is_some_and(|s| matches!(s, "0" | "1" | "2" | "3" | "4" | "5"))),
    // The name shown on comments and changes.
    // Invisible characters (direction marks, zero-width) are taken out on save (`tidy`) and
    // refused here, so a stored name can never show differently from how it reads.
    ("author_name", |v| v.as_str().is_some_and(|s| s.chars().count() <= 100 && !s.chars().any(|c| c.is_control() || invisible(c)))),
];

/// Characters that change how text is drawn without being seen: direction marks and overrides,
/// zero-width spaces and non-joiners, the word joiner and the byte order mark. The zero-width
/// joiner (U+200D) is not here: emoji are built with it.
pub fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200C}' | '\u{200E}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}' | '\u{00AD}')
}

/// What a save may quietly tidy before checking: the author name loses invisible characters.
/// Everything else is checked as sent.
pub fn tidy(name: &str, v: &Value) -> Value {
    match (name, v.as_str()) {
        ("author_name", Some(s)) if s.chars().any(invisible) => Value::String(s.chars().filter(|c| !invisible(*c)).collect()),
        _ => v.clone(),
    }
}

fn one_of(v: &Value, words: &[&str]) -> bool {
    v.as_str().is_some_and(|s| words.contains(&s))
}

/// A list of distinct words, each from `words`.
fn words_from(v: &Value, words: &[&str]) -> bool {
    v.as_array().is_some_and(|a| a.iter().all(|x| one_of(x, words)) && a.iter().enumerate().all(|(i, x)| !a[..i].contains(x)))
}

fn hex_colour(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Only lower-case letters, dots and underscores, and not too long.
pub fn name_shape_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME_LEN && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'_')
}

/// Whether `name` is on the list.
pub fn known(name: &str) -> bool {
    NAMES.iter().any(|(n, _)| *n == name)
}

/// Checks one value for `name` (`null` = back to the default, always allowed for a known name).
pub fn check(name: &str, v: &Value) -> Result<(), String> {
    if !name_shape_ok(name) {
        return Err("A setting name may only hold a-z, dots and underscores.".into());
    }
    let Some((_, ok)) = NAMES.iter().find(|(n, _)| *n == name) else {
        return Err(format!("'{name}' is not a setting that can be saved."));
    };
    if v.is_null() {
        return Ok(());
    }
    if v.to_string().len() > if name == "docs.my_styles" { MAX_STYLES_BYTES } else { MAX_VALUE_BYTES } {
        return Err(format!("The value for '{name}' is too long."));
    }
    if !ok(v) {
        return Err(format!("That is not a value '{name}' can take."));
    }
    Ok(())
}

/// One stored setting: its value (`Null` = reset to the default) and when it was chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub v: Value,
    pub t: u64,
}

impl Entry {
    /// Reads a stored `{"v": .., "t": ..}` strictly: anything else is `None` (damaged).
    pub fn read(x: &Value) -> Option<Entry> {
        let o = x.as_object()?;
        if o.len() != 2 {
            return None;
        }
        Some(Entry { v: o.get("v")?.clone(), t: o.get("t")?.as_u64()? })
    }

    pub fn to_value(&self) -> Value {
        serde_json::json!({ "v": self.v, "t": self.t })
    }
}

/// The settings to send back: every KNOWN name, each checked. Names not on the list (from a
/// later build, say) are left in the file but not sent. A known entry that is damaged (not
/// `{"v", "t"}`) is an error, never skipped: a reply that quietly left it out would look like
/// "never chosen", and the browser would then act on that guess. A well-formed entry whose value
/// today's rule refuses (a later build tightened the rule) counts as unset for that one name:
/// the default applies and any save replaces it, so one old value never blocks every save.
pub fn shown(area: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for (name, x) in area {
        if !known(name) {
            continue;
        }
        let e = Entry::read(x).ok_or_else(|| format!("The saved setting '{name}' is damaged."))?;
        if check(name, &e.v).is_err() {
            continue;
        }
        out.insert(name.clone(), e.to_value());
    }
    Ok(out)
}

/// Applies `changes` (`{name: {"v": value, "t": millis?}}`) to the stored `area`, at server time
/// `now`. Every change is checked before any is applied: one bad name or value refuses the whole
/// save and `area` is left exactly as it was. A change's `t` is believed only up to `now` (a
/// browser clock running fast cannot win forever); a change without `t` is stamped `now` and wins
/// a tie (it is the newest thing the server has heard, even in the same millisecond). Per name
/// the later `t` wins; a tie with a sent `t` keeps what is stored. A stored value that today's
/// rule refuses counts as unset (see [`shown`]). The result must still fit
/// [`MAX_AREA_BYTES`] or nothing changes.
pub fn merge(area: &mut Map<String, Value>, changes: &Value, now: u64) -> Result<(), String> {
    let Some(changes) = changes.as_object() else {
        return Err("Send the changes as {\"name\": {\"v\": value}}.".into());
    };
    if changes.len() > NAMES.len() {
        return Err("Too many settings in one save.".into());
    }
    let mut apply = Vec::with_capacity(changes.len());
    for (name, c) in changes {
        let c = c.as_object().ok_or_else(|| format!("The change for '{name}' must be {{\"v\": value}}."))?;
        if c.keys().any(|k| k != "v" && k != "t") {
            return Err(format!("The change for '{name}' may only hold v and t."));
        }
        let v = tidy(name, c.get("v").ok_or_else(|| format!("The change for '{name}' has no value (v)."))?);
        check(name, &v)?;
        let t = match c.get("t") {
            None => now,
            Some(t) => {
                t.as_u64().filter(|t| *t > 0).ok_or_else(|| format!("The time for '{name}' must be a whole number of milliseconds."))?.min(now)
            }
        };
        // What is stored for this name must be readable before it may be replaced or kept.
        let stored = match area.get(name.as_str()) {
            None => None,
            Some(x) => Some(Entry::read(x).ok_or_else(|| format!("The saved setting '{name}' is damaged; nothing changed."))?),
        }
        .filter(|s| check(name, &s.v).is_ok());
        let unstamped = c.get("t").is_none();
        if stored.is_none_or(|s| t > s.t || (unstamped && t == s.t)) {
            apply.push((name.clone(), Entry { v: v.clone(), t }));
        }
    }
    let mut next = area.clone();
    for (name, e) in apply {
        next.insert(name, e.to_value());
    }
    if Value::Object(next.clone()).to_string().len() > MAX_AREA_BYTES {
        return Err("Your saved settings would be too large; nothing changed.".into());
    }
    *area = next;
    Ok(())
}

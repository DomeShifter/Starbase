//! Drive's view choices follow the account (card 142 slice 5): list or grid, sort, the list's
//! hidden columns, the grid's cards and the folder tree's "how much to show". Drive keeps asking
//! for its old browser keys (`starsheets_home_*`, `tree_scope_drive`); this module answers them
//! from the settings engine while a person is signed in, and sends their changes there.
//!
//! Rules (card 142, James): a person whose account has no saved choices gets the defaults (what
//! this browser held is never copied, never asked about); this browser's old choices are offered
//! once through the one-time question ([`crate::settings_ask`]) and then cleared, so they are never
//! anyone else's later; Reset resets these too (they are names in the engine). Column widths stay
//! on this computer (screens differ): only the hidden/shown part of the columns key follows.
//! Nobody known to be signed in yet, the question still waiting, or no browser (desktop, tests of
//! the app): the old keys are read and written as before.

use crate::settings_sync::Local;
use serde_json::{Map, Value};

/// Each old browser key and the account setting it now lives in.
pub const KEYS: &[(&str, &str)] = &[
    ("starsheets_home_list", "drive.view"),
    ("starsheets_home_sort", "drive.sort"),
    ("starsheets_home_cols", "drive.hidden_columns"),
    ("starsheets_home_grid", "drive.grid"),
    ("tree_scope_drive", "drive.tree_scope"),
];

/// The list's columns in order (Drive's `viewopts::COLS`).
const COLS: [&str; 4] = ["owner", "modified", "type", "size"];

/// The account setting behind an old key (`None` = a key that stays in the browser).
pub fn name_for(key: &str) -> Option<&'static str> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, n)| *n)
}

/// An old key's stored words as the account's value (`None` = not a choice: junk, or for the
/// columns key, only widths). Every value is checked by the engine's own rules.
pub fn to_account(key: &str, word: &str) -> Option<Value> {
    let name = name_for(key)?;
    let v = match key {
        "starsheets_home_list" => Value::from(match word {
            "1" => "list",
            "0" => "grid",
            _ => return None,
        }),
        "starsheets_home_cols" => {
            let hidden: Vec<Value> = COLS
                .iter()
                .filter(|c| word.split(',').any(|p| p.strip_prefix('-').is_some_and(|p| p.split('=').next() == Some(**c))))
                .map(|c| Value::from(*c))
                .collect();
            if hidden.is_empty() && widths_only(Some(word)) == word {
                // Only widths (or nothing): no choice about which columns show.
                return None;
            }
            Value::Array(hidden)
        }
        _ => Value::from(word),
    };
    crate::settings::check(name, &v).ok().map(|()| v)
}

/// What Drive reads for `key`: the account's value in the old key's words. `account` = the value
/// in use (`None` = never chosen or reset: the default, read as nothing stored); `local` = what
/// this browser holds under `key` (only its column widths are used).
pub fn to_word(key: &str, account: Option<&Value>, local: Option<&str>) -> Option<String> {
    let account = account.filter(|v| name_for(key).is_some_and(|n| crate::settings::check(n, v).is_ok()));
    match key {
        "starsheets_home_cols" => {
            let hidden = |c: &str| account.and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(c)));
            let widths = widths_only(local);
            let width =
                |c: &str| widths.split(',').find(|p| p.split('=').next() == Some(c)).and_then(|p| p.split_once('=')).map(|(_, w)| w.to_string());
            let parts: Vec<String> = COLS
                .iter()
                .filter_map(|c| {
                    let w = width(c);
                    (hidden(c) || w.is_some())
                        .then(|| format!("{}{c}{}", if hidden(c) { "-" } else { "" }, w.map(|w| format!("={w}")).unwrap_or_default()))
                })
                .collect();
            (!parts.is_empty()).then(|| parts.join(","))
        }
        "starsheets_home_list" => account?.as_str().map(|v| if v == "list" { "1" } else { "0" }.to_string()),
        _ => account?.as_str().map(str::to_string),
    }
}

/// The column widths part of the columns key ("key=width", comma separated, in column order).
pub fn widths_only(local: Option<&str>) -> String {
    let parts: Vec<&str> = local
        .unwrap_or("")
        .split(',')
        .filter_map(|p| {
            let p = p.strip_prefix('-').unwrap_or(p);
            let (k, w) = p.split_once('=')?;
            (COLS.contains(&k) && w.parse::<f32>().is_ok_and(f32::is_finite)).then_some(p)
        })
        .collect();
    parts.join(",")
}

/// Whether the engine answers for `l`'s owner now: someone is known to be signed in, their
/// account was read, and the one-time question is not waiting (`held`).
fn follows(l: &Local, held: bool) -> bool {
    !held && !l.owner().is_empty() && l.is_fresh()
}

/// [`read`]'s work: `Some(answer)` when the engine answers `key` (see [`follows`]), `None` = read
/// this browser's key as before.
pub fn read_with(l: &Local, held: bool, key: &str, local: Option<&str>) -> Option<Option<String>> {
    let name = name_for(key)?;
    follows(l, held).then(|| to_word(key, l.get(name).as_ref(), local))
}

/// [`write`]'s work: `Some(local)` when the choice went to the account (`local` = what this
/// browser keeps under `key` now: the widths for the columns key, else nothing), `None` = keep it
/// in this browser as before (not answered by the engine, or refused).
pub fn write_with(l: &mut Local, held: bool, key: &str, word: &str, now: u64) -> Option<Option<String>> {
    let name = name_for(key)?;
    if !follows(l, held) {
        return None;
    }
    let v = if key == "starsheets_home_cols" {
        // Every column shown is a choice too (the stored words then hold only widths).
        Some(to_account(key, word).unwrap_or(Value::Array(Vec::new())))
    } else {
        to_account(key, word)
    }?;
    if l.get(name).as_ref() != Some(&v) {
        l.set(name, v, now).ok()?;
    }
    Some((key == "starsheets_home_cols").then(|| widths_only(Some(word))))
}

/// This browser's own old choices (`{name: value}`) for the one-time question, read with `get`.
pub fn here_with(get: impl Fn(&str) -> Option<String>) -> Map<String, Value> {
    KEYS.iter().filter_map(|(k, n)| Some((n.to_string(), to_account(k, &get(k)?)?))).collect()
}

/// What decides Drive's view now (whose account, held or not, the values in use): when it changes
/// (signed in, the question answered, another computer's choice picked up, Reset, Undo), Drive
/// reads its view choices again.
pub fn stamp_with(l: Option<&Local>, held: bool) -> String {
    let Some(l) = l.filter(|l| follows(l, held)) else { return String::new() };
    let values: Vec<Value> = KEYS.iter().map(|(_, n)| l.get(n).unwrap_or(Value::Null)).collect();
    format!("{}\n{}", l.owner(), Value::Array(values))
}

/// Drive's read of an old key (see [`read_with`]).
pub fn read(key: &str) -> Option<Option<String>> {
    name_for(key)?;
    let held = crate::settings_ask::hold();
    let local = crate::scheme::stored(key);
    crate::settings_sync::with_local(|l| read_with(l, held, key, local.as_deref())).flatten()
}

/// Drive's write of an old key: true = taken by the account (nothing else to do).
pub fn write(key: &str, word: &str) -> bool {
    if name_for(key).is_none() {
        return false;
    }
    let held = crate::settings_ask::hold();
    let now = now();
    let Some(Some(local)) = crate::settings_sync::with_local(|l| write_with(l, held, key, word, now)) else { return false };
    crate::settings_sync::keep_now();
    match local {
        Some(w) if !w.is_empty() => crate::scheme::store(key, &w),
        _ => crate::scheme::unstore(key),
    }
    true
}

/// This browser's old Drive choices, for the one-time question.
pub fn here() -> Map<String, Value> {
    here_with(crate::scheme::stored)
}

/// Called once the one-time question is settled for someone: this browser's old choices have
/// been offered (or ignored for an empty account), so they are cleared and never anyone else's.
/// Column widths stay. Only the keys whose rows are in `asked` (what the person has now been asked
/// about, [`crate::settings_ask::asked_rows`]): a key never offered is never removed (review r1 M1).
pub fn clear_here(asked: &[String]) {
    for (key, _) in KEYS.iter().filter(|(_, n)| asked.iter().any(|a| a == n)) {
        let keep = if *key == "starsheets_home_cols" { widths_only(crate::scheme::stored(key).as_deref()) } else { String::new() };
        if keep.is_empty() {
            crate::scheme::unstore(key);
        } else {
            crate::scheme::store(key, &keep);
        }
    }
}

/// See [`stamp_with`].
pub fn stamp() -> String {
    let held = crate::settings_ask::hold();
    crate::settings_sync::with_local(|l| stamp_with(Some(l), held)).unwrap_or_else(|| stamp_with(None, held))
}

fn now() -> u64 {
    #[cfg(target_arch = "wasm32")]
    return js_sys::Date::now() as u64;
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
#[path = "settings_view_tests.rs"]
mod tests;

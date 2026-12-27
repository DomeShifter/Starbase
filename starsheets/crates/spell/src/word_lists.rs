//! Words out of typed or pasted text and out of a file, and back into one: the ways into and out of a
//! person's dictionary that take many words at once. A space, a comma and a semicolon separate words:
//! the checker looks at single words, so "New Malden" kept as one would never do anything.

use std::collections::HashSet;

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::own_words::{Entry, key};

/// The largest file that is read.
pub const MAX_FILE: usize = 20 << 20;

/// What a text held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// As they were typed, each once.
    pub words: Vec<String>,
    /// How many can't be kept: no letter in it, or too long.
    pub unfit: usize,
}

/// Whether `c` stands between two words.
pub fn separates(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | ';')
}

/// The words of typed or pasted text.
pub fn split(text: &str) -> Found {
    gather(text.split(separates))
}

fn gather<'a>(words: impl Iterator<Item = &'a str>) -> Found {
    let (mut found, mut seen) = (Found::default(), HashSet::new());
    for w in words.filter(|w| !w.is_empty()) {
        if !w.chars().any(char::is_alphabetic) || Entry::new(w).check().is_err() {
            found.unfit += 1;
        } else if seen.insert(key(w)) {
            found.words.push(w.to_string());
        }
    }
    found
}

/// The words of a file: a plain list, or a dictionary for a spell checker (`.dic`: a line with how many
/// there are, then `word/FLAGS`). `Err` says why there are none.
pub fn from_file(name: &str, bytes: &[u8]) -> Result<Found, &'static str> {
    if bytes.len() > MAX_FILE {
        return Err("The file is too large.");
    }
    let text = decode(bytes).ok_or("The file could not be read: it is not a text file in UTF-8 or UTF-16.")?;
    let mut lines = text.lines().skip_while(|l| l.trim().is_empty()).peekable();
    let count = |l: &&str| !l.trim().is_empty() && l.trim().bytes().all(|b| b.is_ascii_digit());
    let counted = lines.next_if(count).is_some();
    let found = if counted || name.to_lowercase().ends_with(".dic") {
        let words: Vec<String> = lines.flat_map(|l| l.split(separates).filter(|w| !about(w)).map(without_flags)).collect();
        gather(words.iter().map(String::as_str))
    } else {
        gather(lines.flat_map(|l| l.split(separates)))
    };
    if found.words.is_empty() { Err("There are no words in the file.") } else { Ok(found) }
}

/// A `.dic` line's notes on its word: "po:noun", "ph:nite".
fn about(field: &str) -> bool {
    let b = field.as_bytes();
    b.len() > 2 && b[2] == b':' && b[..2].iter().all(u8::is_ascii_lowercase)
}

/// "work/DGS" is "work"; "and\/or" has no flags.
fn without_flags(field: &str) -> String {
    let (mut out, mut chars) = (String::new(), field.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.next_if_eq(&'/').is_some() => out.push('/'),
            '/' if !out.is_empty() => break,
            c => out.push(c),
        }
    }
    out
}

/// UTF-8 or UTF-16, by its mark; UTF-16 without one is known by its empty bytes.
fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |b: &[u8], of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|p| of(*p)).collect();
        b.len().is_multiple_of(2).then(|| String::from_utf16(&units).ok()).flatten()
    };
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [a, 0, ..] if *a != 0 => wide(bytes, u16::from_le_bytes),
        [0, a, ..] if *a != 0 => wide(bytes, u16::from_be_bytes),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    };
    text.filter(|t| !t.contains('\0'))
}

/// A file with these words: UTF-8, one on each line.
pub fn to_file(words: &[String]) -> Vec<u8> {
    words.iter().flat_map(|w| [w.as_str(), "\n"]).collect::<String>().into_bytes()
}

/// `word` for finding and sorting: small letters without accents.
pub fn fold(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in key(word).nfd().filter(|c| !is_combining_mark(*c)) {
        match c {
            'ø' => out.push('o'),
            'ł' => out.push('l'),
            'đ' => out.push('d'),
            'ı' => out.push('i'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
#[path = "word_lists_tests.rs"]
mod tests;

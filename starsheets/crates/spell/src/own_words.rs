//! The rules for a person's own words that every app shares: what pasted text becomes on import,
//! and how many words an account keeps.

use crate::MAX_WORD_CHARS;

/// Most words an account can keep (the server's limit, `MAX_WORDS` in its words.rs).
pub const MAX_WORDS: usize = 5000;

/// The words of pasted or old text (one per line, or separated by commas or spaces): trimmed, lower
/// case, no duplicates, no longer than a word can be, and only as many as still fit next to
/// the `have` words the account already keeps.
pub fn import_words(text: &str, have: usize) -> Vec<String> {
    let room = MAX_WORDS.saturating_sub(have);
    let mut out: Vec<String> = Vec::new();
    if room == 0 {
        return out;
    }
    for w in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let w = w.trim().to_lowercase();
        if w.is_empty() || w.chars().count() > MAX_WORD_CHARS || !w.chars().any(char::is_alphabetic) || out.contains(&w) {
            continue;
        }
        out.push(w);
        if out.len() >= room {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_cleans_and_respects_the_limit() {
        assert_eq!(import_words("Kanban\n kanban \nstarbase, Priya\n\n123\n", 0), vec!["kanban", "starbase", "priya"]);
        assert!(import_words(&"x".repeat(MAX_WORD_CHARS + 1), 0).is_empty());
        let many: String = (0..20).map(|i| format!("w{}x\n", "a".repeat(i + 1))).collect();
        assert_eq!(import_words(&many, MAX_WORDS - 3).len(), 3);
        assert!(import_words("a\nb", MAX_WORDS).is_empty());
    }
}

//! What each function does, in plain words: `app/help/en.json`, keyed by the function's English
//! name. Another language is another file of the same shape. The tests (help_tests.rs) check
//! every name, part and example against the engine.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::scan::Token;

#[derive(serde::Deserialize, Debug)]
pub struct Help {
    /// What the function does, in one or two sentences.
    pub about: String,
    /// A whole formula; empty for a function that can't work here.
    #[serde(default)]
    pub example: String,
    /// What the example does.
    #[serde(default)]
    pub example_says: String,
    pub parts: Vec<Part>,
    /// Which of the filled test sheets the example is tried on (tests only).
    #[cfg(test)]
    #[serde(default)]
    pub sheet: String,
}

#[derive(serde::Deserialize, Debug)]
pub struct Part {
    pub name: String,
    pub text: String,
    /// More of these can follow.
    pub repeats: bool,
}

pub static ALL: LazyLock<HashMap<String, Help>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../help/en.json")).inspect_err(|e| log::error!("function help: {e}")).unwrap_or_default());

/// A part's name without its number: `criteria2` and `criteria1` are explained together.
fn base(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

impl Help {
    /// Which explanation belongs to a part of the signature.
    pub fn part_for(&self, token: &Token) -> Option<usize> {
        let named = |test: &dyn Fn(&Part) -> bool| self.parts.iter().rposition(test);
        named(&|p| p.name == token.name).or_else(|| named(&|p| p.repeats && base(&p.name) == base(&token.name)))
    }

    /// Whether the explanations follow the signature: each part of either has one in the other,
    /// in the same order.
    #[cfg(test)]
    pub fn fits(&self, s: &super::scan::Signature) -> bool {
        let tokens = || s.tokens.iter().filter(|t| !t.dots);
        let own = |t: &Token| self.parts.iter().position(|p| p.name == t.name);
        tokens().all(|t| self.part_for(t).is_some()) && tokens().filter_map(own).eq(0..self.parts.len())
    }
}

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;

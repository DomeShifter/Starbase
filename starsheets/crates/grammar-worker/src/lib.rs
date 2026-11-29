//! The grammar checker: Harper behind Starbase's rule policy.
//!
//! [`Checker::check`] takes a paragraph and returns [`Finding`]s in byte offsets. [`answer`] is the
//! whole worker: a request message in, a reply message out (`src/main.rs` only moves the text).
//! Which rules run is decided in starbase-grammar ([`starbase_grammar::RULES_OFF`],
//! [`starbase_grammar::shown`]): mistakes only, no style advice, no spelling.

use std::cell::RefCell;
use std::collections::HashMap;

use harper_core::linting::{Lint, LintGroup, Suggestion};
use harper_core::spell::FstDictionary;
use harper_core::{Dialect as HarperDialect, Document};
use starbase_grammar::{Dialect, Finding, MAX_TEXT, RULES_OFF};

/// Suggestions shown for one finding.
const MAX_SUGGESTIONS: usize = 5;

pub struct Checker {
    group: LintGroup,
}

impl Checker {
    /// Builds the rules (about half a second: do it off the page's thread).
    pub fn new(dialect: Dialect) -> Checker {
        let harper = match dialect {
            Dialect::British => HarperDialect::British,
            Dialect::American => HarperDialect::American,
        };
        let mut group = LintGroup::new_curated(FstDictionary::curated(), harper);
        for rule in RULES_OFF {
            group.config.set_rule_enabled(rule, false);
        }
        Checker { group }
    }

    /// The mistakes in one paragraph, in order, none overlapping.
    pub fn check(&mut self, text: &str) -> Vec<Finding> {
        if text.trim().is_empty() || text.len() > MAX_TEXT {
            return Vec::new();
        }
        let mut found: Vec<Finding> =
            self.check_all(text).into_iter().filter(|(kind, f)| starbase_grammar::shown(&f.rule, kind)).map(|(_, f)| f).collect();
        found.sort_by(|a, b| (a.start, a.end, &a.rule).cmp(&(b.start, b.end, &b.rule)));
        let mut end = 0;
        found.retain(|f| {
            let keep = f.start >= end;
            if keep {
                end = f.end;
            }
            keep
        });
        found
    }
}

impl Checker {
    /// Everything the rules that are on say about `text`, each with Harper's kind for it
    /// ("Agreement", "Style", ...), before the kinds policy and unsorted. For trying rules out.
    pub fn check_all(&mut self, text: &str) -> Vec<(String, Finding)> {
        let chars: Vec<char> = text.chars().collect();
        // Harper counts characters; the apps count bytes.
        let mut byte_at: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        byte_at.push(text.len());
        let doc = Document::new_plain_english_curated(text);
        let mut found = Vec::new();
        for (rule, lints) in self.group.organized_lints(&doc) {
            for lint in lints {
                if let Some(f) = finding(&rule, &lint, &chars, &byte_at) {
                    found.push((format!("{:?}", lint.lint_kind), f));
                }
            }
        }
        found
    }
}

/// One Harper lint as a finding: its range in bytes and its suggestions as replacement text.
fn finding(rule: &str, lint: &Lint, chars: &[char], byte_at: &[usize]) -> Option<Finding> {
    let (mut start, mut end) = (lint.span.start, lint.span.end);
    if start >= end || end > chars.len() {
        return None;
    }
    let current: String = chars.get(start..end)?.iter().collect();
    let mut suggestions: Vec<String> = Vec::new();
    let mut removes = false;
    for s in &lint.suggestions {
        let text = match s {
            Suggestion::ReplaceWith(with) => with.iter().collect::<String>(),
            Suggestion::InsertAfter(more) => current.chars().chain(more.iter().copied()).collect(),
            Suggestion::Remove => {
                removes = true;
                continue;
            }
        };
        if !text.is_empty() && text != current && !suggestions.contains(&text) && suggestions.len() < MAX_SUGGESTIONS {
            suggestions.push(text);
        }
    }
    // "Remove this" cannot be offered as an empty menu entry: mark its neighbour too and
    // offer the neighbour alone ("the the" -> "the").
    if removes
        && suggestions.is_empty()
        && let Some((s, e, keep)) = with_neighbour(chars, start, end)
    {
        (start, end) = (s, e);
        suggestions.push(keep);
    }
    Some(Finding { start: *byte_at.get(start)?, end: *byte_at.get(end)?, message: one_line(&lint.message), suggestions, rule: rule.to_string() })
}

/// The range `start..end` widened over the spaces and the word before it (else after it), and
/// that word: what is left once `start..end` is removed.
fn with_neighbour(chars: &[char], start: usize, end: usize) -> Option<(usize, usize, String)> {
    let word = |c: &char| c.is_alphanumeric() || *c == '\'' || *c == '\u{2019}';
    let before = chars.get(..start)?;
    // Stray spaces ("a hat , and"): mark the word before them with the spaces, keep the word.
    if chars.get(start..end)?.iter().all(|c| *c == ' ') {
        let len = before.iter().rev().take_while(|c| word(c)).count();
        let s = start.checked_sub(len).filter(|_| len > 0)?;
        return Some((s, end, chars.get(s..start)?.iter().collect()));
    }
    let gap = before.iter().rev().take_while(|c| **c == ' ').count();
    let len = before.iter().rev().skip(gap).take_while(|c| word(c)).count();
    if gap > 0 && len > 0 {
        let s = start.checked_sub(gap)?.checked_sub(len)?;
        return Some((s, end, chars.get(s..s.checked_add(len)?)?.iter().collect()));
    }
    let after = chars.get(end..)?;
    let gap = after.iter().take_while(|c| **c == ' ').count();
    let len = after.iter().skip(gap).take_while(|c| word(c)).count();
    if gap > 0 && len > 0 {
        let s = end.checked_add(gap)?;
        let e = s.checked_add(len)?;
        return Some((start, e, chars.get(s..e)?.iter().collect()));
    }
    None
}

/// Harper's messages are short Markdown; the menu shows plain text on one line.
fn one_line(message: &str) -> String {
    message.replace('`', "\"").split_whitespace().collect::<Vec<_>>().join(" ")
}

thread_local! {
    /// One set of rules per dialect, built the first time it is asked for.
    static CHECKERS: RefCell<HashMap<Dialect, Checker>> = RefCell::new(HashMap::new());
}

/// The worker: a request message ([`starbase_grammar::request_json`]) in, the reply out.
pub fn answer(request: &str) -> String {
    let Some((id, dialect, texts)) = starbase_grammar::parse_request(request) else {
        return starbase_grammar::error_json("request not understood");
    };
    CHECKERS.with(|c| {
        let mut c = c.borrow_mut();
        let checker = c.entry(dialect).or_insert_with(|| Checker::new(dialect));
        let results: Vec<Vec<Finding>> = texts.iter().map(|t| checker.check(t)).collect();
        starbase_grammar::reply_json(id, &results)
    })
}

#[cfg(test)]
mod tests;

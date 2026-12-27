//! `/api/grammar`: a second grammar pass on the server, by LanguageTool (card 77).
//!
//! The browser's own checker (Harper, crates/grammar-worker) runs first and needs no server. This
//! route adds LanguageTool when the owner runs one next to Starbase (the optional `languagetool`
//! service in docker/compose.yml) and points `STARBASE_LANGUAGETOOL_URL` at it, e.g.
//! `http://languagetool:8010`. Not set: grammar on the server is simply off (`{"on": false}`).
//!
//! - `GET /api/grammar` → `{"on": bool}`.
//! - `POST /api/grammar` with the shared crate's request (`starbase_grammar::request_json`:
//!   `{"id", "dialect": "en-GB"|"en-US"…, "texts": [...]}`) → its reply (`reply_json`: one list of
//!   findings per text, byte ranges, message, suggestions, rule). Off → the same reply with no
//!   findings and `"off": true`.
//!
//! Signed-in people only; at most [`MAX_TEXT`] characters per request (all texts together); a
//! per-person rate limit. Spelling, style and typography are left out: starbase-spell does spelling,
//! and style is advice, not mistakes. Nothing is stored or logged: only two counters are kept.

use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::Response;
use serde_json::{Value, json};
use starbase_grammar::{Finding, MAX_TEXT, parse_request, reply_json, request_language};
use starbase_spell::Language;

use crate::auth::User;
use crate::guard::{self, LIMITS};
use crate::{error, send_json, setting};

/// The setting naming LanguageTool's address (its `/v2/check` is added).
pub const URL_SETTING: &str = "STARBASE_LANGUAGETOOL_URL";

/// LanguageTool categories never asked for: style and typography (advice and quote/space
/// niggles, not mistakes). Not TYPOS: that category also holds real grammar rules (it is,
/// your/you're, modal "of", i): the bench lost half its catches when it was switched off.
const CATEGORIES_OFF: &str = "STYLE,TYPOGRAPHY";
/// Its spelling-dictionary rules (starbase-spell does spelling), asked off and also dropped
/// from the answer by id prefix. Each language's own are in the table (`grammar_spelling`).
const SPELLING_RULES: [&str; 2] = ["HUNSPELL_RULE", "HUNSPELL_NO_SUGGEST_RULE"];
const SPELLING_PREFIXES: &[&str] = &["MORFOLOGIK", "HUNSPELL"];
/// Finding kinds (LanguageTool's `issueType`) dropped even when another category carries them.
/// "misspelling" is NOT here: LanguageTool tags a/an, their/there and affect/effect with it.
const ISSUES_OFF: &[&str] = &["style", "typographical", "whitespace"];
/// How long one check may take; LanguageTool answers a paragraph in ~20 ms when warm.
const TIMEOUT: Duration = Duration::from_secs(20);
/// LanguageTool's answer is read up to this size.
const MAX_REPLY: u64 = 4 * 1024 * 1024;
/// Suggestions kept per finding (LanguageTool can offer dozens).
const MAX_SUGGESTIONS: usize = 5;

/// Requests answered and paragraphs checked since start: the only things kept.
pub static CHECKS: AtomicU64 = AtomicU64::new(0);
pub static FAILED: AtomicU64 = AtomicU64::new(0);

/// LanguageTool's address from the setting; `None` (grammar off) when unset or blank.
pub fn configured() -> Option<String> {
    setting(URL_SETTING).map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty())
}

pub(crate) async fn route(m: &str, p: &[String], on: bool, me: Option<&User>, ip: Option<IpAddr>, body: &Bytes) -> Option<Response<Body>> {
    if p.len() != 1 || p[0] != "grammar" {
        return None;
    }
    if on && me.is_none() {
        return Some(error(401, "Sign in first."));
    }
    let url = configured();
    Some(match m {
        "GET" => send_json(&json!({ "on": url.is_some() }), 200),
        "POST" => {
            let who =
                me.map_or_else(|| format!("grammar-ip:{}", ip.map(|i| i.to_string()).unwrap_or_default()), |u| format!("grammar:{}", u.username));
            answer(url, &who, body).await
        }
        _ => error(405, "GET or POST only."),
    })
}

/// The POST, with LanguageTool's address (`None` = off) given, so tests can choose it.
pub(crate) async fn answer(url: Option<String>, who: &str, body: &Bytes) -> Response<Body> {
    let request = std::str::from_utf8(body).ok();
    let Some((id, _, texts)) = request.and_then(parse_request) else {
        return error(400, "Expected {\"id\", \"dialect\", \"texts\": [...]}.");
    };
    if texts.iter().map(|t| t.chars().count()).sum::<usize>() > MAX_TEXT {
        return error(413, "Too much text at once (20,000 characters at most).");
    }
    let Some(url) = url else {
        let mut v: Value = serde_json::from_str(&reply_json(id, &vec![Vec::new(); texts.len()])).unwrap_or_default();
        v["off"] = json!(true);
        return send_json(&v, 200);
    };
    if !LIMITS.take(who, guard::GRAMMAR_USER) {
        return error(429, "Too many grammar checks; try again in a moment.");
    }
    if texts.iter().all(|t| t.trim().is_empty()) {
        return reply(id, &vec![Vec::new(); texts.len()]);
    }
    // No language named: the default. One without grammar rules has nothing to find, never English mistakes.
    let lang = request.and_then(request_language).map_or_else(|| Some(Language::default()), |code| Language::from_code(&code));
    let Some(grammar) = lang.and_then(|l| l.row().grammar) else {
        return reply(id, &vec![Vec::new(); texts.len()]);
    };
    CHECKS.fetch_add(1, Ordering::Relaxed);
    match crate::lockstat::spawn_blocking(move || check(&url, grammar, &texts)).await {
        Ok(Ok(results)) => reply(id, &results),
        _ => {
            FAILED.fetch_add(1, Ordering::Relaxed);
            error(502, "The grammar server did not answer.")
        }
    }
}

fn reply(id: u64, results: &[Vec<Finding>]) -> Response<Body> {
    send_json(&serde_json::from_str(&reply_json(id, results)).unwrap_or_default(), 200)
}

/// One LanguageTool call for all `texts` (joined by blank lines, which LanguageTool treats as
/// paragraph breaks), its findings split back per text.
fn check(url: &str, language: &str, texts: &[String]) -> Result<Vec<Vec<Finding>>, String> {
    let joined = texts.join("\n\n");
    let rules_off = Language::all().iter().flat_map(|l| l.row().grammar_spelling).copied().chain(SPELLING_RULES).collect::<Vec<_>>().join(",");
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .user_agent(concat!("Starbase/", env!("CARGO_PKG_VERSION")))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let form = [
        ("text", joined.as_str()),
        ("language", language),
        ("level", "default"),
        ("disabledCategories", CATEGORIES_OFF),
        ("disabledRules", rules_off.as_str()),
    ];
    let mut resp = agent.post(format!("{url}/v2/check")).send_form(form).map_err(|e| e.to_string())?;
    if resp.status() != 200 {
        return Err(format!("LanguageTool said {}", resp.status()));
    }
    let bytes = resp.body_mut().with_config().limit(MAX_REPLY).read_to_vec().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok(split(texts, &v))
}

/// LanguageTool's matches (offsets in UTF-16 units of the joined text) → findings per text, in
/// byte ranges of that text. A match across two texts (cannot happen with the blank-line join, but
/// the reply is not trusted) or of a kind we leave out is dropped.
pub(crate) fn split(texts: &[String], v: &Value) -> Vec<Vec<Finding>> {
    // Where each text starts, in UTF-16 units of the joined text, and a UTF-16 → byte table per text.
    let mut starts = Vec::with_capacity(texts.len());
    let mut at = 0usize;
    let tables: Vec<Vec<usize>> = texts
        .iter()
        .map(|t| {
            starts.push(at);
            let mut table = Vec::with_capacity(t.len() + 1);
            for (b, c) in t.char_indices() {
                for _ in 0..c.len_utf16() {
                    table.push(b);
                }
            }
            table.push(t.len());
            at += table.len() - 1 + 2;
            table
        })
        .collect();
    let mut out = vec![Vec::new(); texts.len()];
    for m in v.get("matches").and_then(Value::as_array).into_iter().flatten() {
        let (Some(off), Some(len)) = (m.get("offset").and_then(Value::as_u64), m.get("length").and_then(Value::as_u64)) else { continue };
        let rule = m.get("rule");
        let issue = rule.and_then(|r| r.get("issueType")).and_then(Value::as_str).unwrap_or("");
        let category = rule.and_then(|r| r.pointer("/category/id")).and_then(Value::as_str).unwrap_or("");
        let rule_id = rule.and_then(|r| r.get("id")).and_then(Value::as_str).unwrap_or("");
        if SPELLING_PREFIXES.iter().any(|p| rule_id.starts_with(p)) || ISSUES_OFF.contains(&issue) || CATEGORIES_OFF.split(',').any(|c| c == category)
        {
            continue;
        }
        let (off, len) = (off as usize, len as usize);
        let Some(i) = starts.iter().rposition(|&s| s <= off) else { continue };
        let table = &tables[i];
        let (a, b) = (off - starts[i], off - starts[i] + len);
        let (Some(&start), Some(&end)) = (table.get(a), table.get(b)) else { continue };
        let f = Finding {
            start,
            end,
            message: heading(m),
            suggestions: m
                .get("replacements")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|r| r.get("value").and_then(Value::as_str).map(str::to_string))
                .take(MAX_SUGGESTIONS)
                .collect(),
            rule: rule.and_then(|r| r.get("id")).and_then(Value::as_str).unwrap_or("").to_string(),
        };
        if f.fits(&texts[i]) {
            out[i].push(f);
        }
    }
    out
}

#[cfg(test)]
#[path = "grammar_tests.rs"]
mod tests;

/// LanguageTool's short messages that say nothing about the finding ("Possible typo" covers
/// "Their is" and "a apple" alike); for these the full message is shown instead.
const VAGUE: [&str; 2] = ["possible typo", "typo"];
/// The longest right-click menu heading, in characters.
const HEADING_MAX: usize = 48;

/// The one-line heading for a match: its short message, or, when that is missing or vague, the
/// first sentence of the full one, cut to fit the menu.
fn heading(m: &Value) -> String {
    let get = |k: &str| m.get(k).and_then(Value::as_str).map(str::trim).unwrap_or("");
    let short = get("shortMessage");
    let text = if short.is_empty() || VAGUE.contains(&short.to_lowercase().as_str()) { get("message") } else { short };
    let text = if text.is_empty() { short } else { text };
    let first = text.split_inclusive(['.', '?', '!']).next().unwrap_or(text).trim();
    if first.chars().count() <= HEADING_MAX {
        return first.to_string();
    }
    let cut: String = first.chars().take(HEADING_MAX - 1).collect();
    format!("{}…", cut.trim_end())
}

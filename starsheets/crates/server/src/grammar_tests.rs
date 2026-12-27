//! Tests for grammar.rs: the route through the real router, and the LanguageTool call against a
//! small fake LanguageTool on a local port.

use super::*;
use crate::tests::{cookie_of, owned, post, send};
use std::io::{Read, Write};
use std::net::TcpListener;

/// A fake LanguageTool answering every `/v2/check` with `reply`; returns its address and a channel
/// carrying each request's form body.
fn fake_lt(reply: Value, status: u16) -> (String, std::sync::mpsc::Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { break };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            // Read the head, then Content-Length bytes of body.
            let body = loop {
                let n = s.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break String::new();
                }
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf).to_string();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text[..h]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                        .unwrap_or(0);
                    if buf.len() >= h + 4 + len {
                        break String::from_utf8_lossy(&buf[h + 4..h + 4 + len]).to_string();
                    }
                }
            };
            let _ = tx.send(body);
            let out = reply.to_string();
            let _ =
                write!(s, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
        }
    });
    (addr, rx)
}

fn lt_match(offset: usize, length: usize, rule: &str, category: &str, issue: &str, fixes: &[&str]) -> Value {
    json!({
        "message": "Long message.", "shortMessage": "Short", "offset": offset, "length": length,
        "replacements": fixes.iter().map(|f| json!({"value": f})).collect::<Vec<_>>(),
        "rule": {"id": rule, "issueType": issue, "category": {"id": category}}
    })
}

fn req(texts: &[&str], dialect: &str) -> Bytes {
    Bytes::from(json!({"id": 7, "dialect": dialect, "texts": texts}).to_string())
}

async fn json_of(r: Response<Body>) -> (u16, Value) {
    let status = r.status().as_u16();
    let b = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

#[test]
fn splits_findings_back_per_text_in_byte_ranges() {
    // "Café its" + "\n\n" + "I seen 😀 it": é is 2 bytes / 1 UTF-16 unit, 😀 is 4 bytes / 2 units.
    let texts = vec!["Café its".to_string(), "I seen 😀 it".to_string()];
    let v = json!({"matches": [
        lt_match(5, 3, "ITS", "GRAMMAR", "grammar", &["it's"]),
        // Second text starts at UTF-16 unit 8 + 2 = 10; "it" is at units 10 + 10 = 20.
        lt_match(20, 2, "AFTER_EMOJI", "GRAMMAR", "grammar", &["them"]),
        lt_match(12, 4, "SEEN", "GRAMMAR", "grammar", &["saw", "have seen", "a", "b", "c", "d"]),
        lt_match(0, 4, "MORFOLOGIK", "TYPOS", "misspelling", &["Cafe"]),
        lt_match(0, 4, "QUOTES", "PUNCTUATION", "typographical", &[]),
        lt_match(6, 6, "ACROSS", "GRAMMAR", "grammar", &[]),
        lt_match(500, 2, "OUTSIDE", "GRAMMAR", "grammar", &[]),
    ]});
    let got = split(&texts, &v);
    assert_eq!(got[0].len(), 1, "{got:?}");
    assert_eq!((got[0][0].start, got[0][0].end, &texts[0][6..9]), (6, 9, "its"));
    assert_eq!((got[0][0].message.as_str(), got[0][0].rule.as_str(), got[0][0].suggestions.clone()), ("Short", "ITS", vec!["it's".to_string()]));
    let rules: Vec<&str> = got[1].iter().map(|f| f.rule.as_str()).collect();
    assert_eq!(rules, ["AFTER_EMOJI", "SEEN"], "spelling, typography, cross-text and out-of-range matches dropped");
    assert_eq!(&texts[1][got[1][0].start..got[1][0].end], "it");
    assert_eq!(&texts[1][got[1][1].start..got[1][1].end], "seen");
    assert_eq!(got[1][1].suggestions.len(), MAX_SUGGESTIONS);
}

#[tokio::test]
async fn asks_languagetool_with_the_right_settings() {
    let reply = json!({"matches": [lt_match(10, 4, "THEN_THAN", "CONFUSED_WORDS", "grammar", &["than"])]});
    let (url, rx) = fake_lt(reply, 200);
    let (status, v) = json_of(answer(Some(url.clone()), "grammar:t1", &req(&["Fine.", "Bigger then me."], "en-US")).await).await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["id"], 7);
    assert_eq!(v["results"][0], json!([]));
    assert_eq!(v["results"][1][0]["start"], 3);
    assert_eq!(v["results"][1][0]["suggestions"], json!(["than"]));
    let form = rx.recv().unwrap();
    for want in [
        "language=en-US",
        "disabledCategories=STYLE%2CTYPOGRAPHY",
        "disabledRules=MORFOLOGIK_RULE_EN_GB%2CMORFOLOGIK_RULE_EN_US%2CHUNSPELL_RULE%2CHUNSPELL_NO_SUGGEST_RULE",
        "text=Fine.%0A%0ABigger+then+me.",
    ] {
        assert!(form.contains(want), "{want} missing in {form}");
    }
    // British by default.
    let (url, rx) = fake_lt(json!({"matches": []}), 200);
    answer(Some(url), "grammar:t1b", &Bytes::from(json!({"id": 1, "texts": ["Colour."]}).to_string())).await;
    assert!(rx.recv().unwrap().contains("language=en-GB"));
}

/// Card 633: text in a language without grammar rules is never checked as if it were English.
#[tokio::test(flavor = "multi_thread")]
async fn s633_a_language_without_grammar_is_not_checked_as_english() {
    for code in ["fr", "qx-QX"] {
        let (url, rx) = fake_lt(json!({"matches": [lt_match(0, 3, "X", "GRAMMAR", "grammar", &["y"])]}), 200);
        let body = req(&["Und so."], code);
        let asked = starbase_spell::pretend::with(3, || {
            tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(answer(Some(url), "grammar:s633", &body)))
        });
        let (status, v) = json_of(asked).await;
        assert_eq!((status, v["results"].clone(), v["off"].clone()), (200, json!([[]]), Value::Null), "{code}");
        assert!(rx.try_recv().is_err(), "{code}: the grammar server was asked");
    }
}

#[tokio::test]
async fn off_limits_and_failures() {
    // Not configured: no error, empty results, "off".
    let (status, v) = json_of(answer(None, "grammar:t2", &req(&["a", "b"], "en-GB")).await).await;
    assert_eq!((status, v["off"].clone(), v["results"].clone()), (200, json!(true), json!([[], []])));
    // Too long (characters, not bytes: 20,000 "é" is 40,000 bytes and still fine).
    let (url, _rx) = fake_lt(json!({"matches": []}), 200);
    let ok = "é".repeat(MAX_TEXT);
    assert_eq!(json_of(answer(Some(url.clone()), "grammar:t3", &req(&[&ok], "en-GB")).await).await.0, 200);
    let long = ["x".repeat(MAX_TEXT / 2), "y".repeat(MAX_TEXT / 2 + 1)];
    assert_eq!(json_of(answer(Some(url.clone()), "grammar:t3", &req(&[&long[0], &long[1]], "en-GB")).await).await.0, 413);
    assert_eq!(json_of(answer(Some(url.clone()), "grammar:t3", &Bytes::from("not json")).await).await.0, 400);
    // LanguageTool down or failing: 502, counted.
    let before = FAILED.load(Ordering::Relaxed);
    assert_eq!(json_of(answer(Some("http://127.0.0.1:1".into()), "grammar:t4", &req(&["Hi there."], "en-GB")).await).await.0, 502);
    let (bad, _rx2) = fake_lt(json!({"error": "x"}), 500);
    assert_eq!(json_of(answer(Some(bad), "grammar:t4", &req(&["Hi there."], "en-GB")).await).await.0, 502);
    assert!(FAILED.load(Ordering::Relaxed) >= before + 2);
    // Rate limit per person: the burst, then 429; someone else is not affected.
    let mut codes = Vec::new();
    for _ in 0..(guard::GRAMMAR_USER.burst as usize + 3) {
        codes.push(json_of(answer(Some(url.clone()), "grammar:busy", &req(&["Hi."], "en-GB")).await).await.0);
    }
    assert!(codes.contains(&429) && codes[0] == 200, "{codes:?}");
    assert_eq!(json_of(answer(Some(url), "grammar:other", &req(&["Hi."], "en-GB")).await).await.0, 200);
}

#[tokio::test]
async fn through_the_router_for_signed_in_people_only() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username":"ann", "name":"Ann", "password":"annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username":"ann", "password":"annpassword"})).await);
    assert!(!ann.is_empty());
    // Not signed in: refused.
    let g = send(&app, &ip, "POST", "/api/grammar", "", &[], req(&["Hi."], "en-GB").to_vec()).await;
    assert_eq!(g.status, 401);
    // Signed in, not the owner; the test environment has no LanguageTool set: off, no error.
    let g = send(&app, &ip, "GET", "/api/grammar", &ann, &[], Vec::new()).await;
    assert_eq!((g.status, g.json["on"].clone()), (200, json!(configured().is_some())));
    if configured().is_none() {
        let g = send(&app, &ip, "POST", "/api/grammar", &ann, &[], req(&["Hi.", "There."], "en-GB").to_vec()).await;
        assert_eq!((g.status, g.json["off"].clone(), g.json["results"].clone()), (200, json!(true), json!([[], []])), "{:?}", g.json);
    }
}

#[test]
fn heading_replaces_a_vague_short_message() {
    let h = |short: &str, long: &str| super::heading(&json!({"shortMessage": short, "message": long}));
    assert_eq!(h("Wrong article", "Use \"an\" before a vowel."), "Wrong article");
    assert_eq!(h("Possible typo", "Did you mean \"there is\"? Their is a place."), "Did you mean \"there is\"?");
    assert_eq!(h("", "Only the long one."), "Only the long one.");
    assert!(h("Possible typo", &"x".repeat(200)).chars().count() <= 48);
}

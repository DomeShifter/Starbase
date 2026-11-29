//! Runs Harper over the grammar bench. Usage: grammar-bench-harper starbase|all < bench.jsonl > findings.jsonl
//! `starbase`: exactly what the apps show (starbase-grammar-worker's Checker::check, British).
//! `all`: every Harper rule on and every kind shown, except SpellCheck (Starbase's speller does spelling).
//! Timings go to stderr: start-up (building the rules), first sentence (cold), mean of the rest (warm),
//! and a 5-sentence paragraph mean.
use harper_core::linting::{LintGroup, Linter};
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document};
use serde_json::{Value, json};
use std::io::BufRead;
use std::time::Instant;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "starbase".into());
    let rows: Vec<Value> = std::io::stdin().lock().lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok()).collect();
    let t0 = Instant::now();
    let mut sb = (mode == "starbase").then(|| starbase_grammar_worker::Checker::new(starbase_grammar::Dialect::British));
    let mut all = (mode != "starbase").then(|| {
        let mut g = LintGroup::new_curated(FstDictionary::curated(), Dialect::British);
        let keys: Vec<String> = g.iter_keys().map(String::from).collect();
        for k in keys {
            g.config.set_rule_enabled(k, true);
        }
        g.config.set_rule_enabled("SpellCheck", false);
        g
    });
    let startup = t0.elapsed();
    let mut check = |text: &str| -> Vec<Value> {
        if let Some(c) = sb.as_mut() {
            c.check(text).into_iter().map(|f| json!({"start": f.start, "end": f.end, "rule": f.rule})).collect()
        } else {
            let g = all.as_mut().unwrap();
            let doc = Document::new_plain_english_curated(text);
            g.lint(&doc)
                .into_iter()
                .map(|l| json!({"start": l.span.start, "end": l.span.end, "rule": format!("{:?}", l.lint_kind)}))
                .collect()
        }
    };
    let mut times = Vec::new();
    for r in &rows {
        let text = r["text"].as_str().unwrap_or("");
        let t = Instant::now();
        let f = check(text);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        println!("{}", json!({"id": r["id"], "findings": f}));
    }
    let paras: Vec<String> = rows.chunks(5).map(|c| c.iter().map(|r| r["text"].as_str().unwrap_or("")).collect::<Vec<_>>().join(" ")).collect();
    let t = Instant::now();
    for p in &paras {
        check(p);
    }
    let para_ms = t.elapsed().as_secs_f64() * 1000.0 / paras.len() as f64;
    let warm = times[1..].iter().sum::<f64>() / (times.len() - 1) as f64;
    eprintln!("TIMING mode={mode} startup_ms={:.0} cold_first_ms={:.1} warm_sentence_ms={warm:.2} warm_paragraph5_ms={para_ms:.2}", startup.as_secs_f64() * 1000.0, times[0]);
}

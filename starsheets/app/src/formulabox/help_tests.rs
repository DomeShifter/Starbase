use std::collections::BTreeSet;

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, Value};
use serde_json::{Value as Json, json};

use super::super::scan::Signature;
use super::*;

/// Functions that can't give an answer here, with the reason: their text says so and has no
/// example (IMPORTRANGE has one: it works once the other spreadsheet's cells have arrived).
const NO_ANSWER: &[(&str, &str)] = &[
    ("CUBEKPIMEMBER", "needs a data cube"),
    ("CUBEMEMBER", "needs a data cube"),
    ("CUBEMEMBERPROPERTY", "needs a data cube"),
    ("CUBERANKEDMEMBER", "needs a data cube"),
    ("CUBESET", "needs a data cube"),
    ("CUBESETCOUNT", "needs a data cube"),
    ("CUBEVALUE", "needs a data cube"),
    ("WEBSERVICE", "fetches from the web"),
    ("FILTERXML", "reads what WEBSERVICE fetched"),
];
const LATER: &[&str] = &["IMPORTRANGE"];
/// The engine's own, never typed by a person.
const INTERNAL: &[&str] = &["ARRAY_LITERAL", "ARRAY_ROW"];

fn functions() -> Vec<(String, String)> {
    gridcraft_engine::cmd::formulas::function_list()
        .iter()
        .filter_map(|f| Some((f["name"].as_str()?.to_string(), f["signature"].as_str()?.to_string())))
        .collect()
}

fn no(name: &str) -> bool {
    NO_ANSWER.iter().any(|(n, _)| *n == name)
}

#[test]
fn every_text_belongs_to_a_function_and_names_its_parts() {
    let functions = functions();
    let mut wrong = Vec::new();
    for (name, h) in ALL.iter() {
        let Some((_, signature)) = functions.iter().find(|(n, _)| n == name) else {
            wrong.push(format!("{name}: no such function"));
            continue;
        };
        let s = Signature::parse(signature).unwrap();
        if !h.fits(&s) {
            wrong.push(format!("{name}: {signature} is explained as {:?}", h.parts.iter().map(|p| &p.name).collect::<Vec<_>>()));
        }
    }
    let missing: Vec<&str> = functions.iter().map(|(n, _)| n.as_str()).filter(|n| !ALL.contains_key(*n) && !INTERNAL.contains(n)).collect();
    println!("{} functions explained, {} still without texts: {}", ALL.len(), missing.len(), missing.join(" "));
    assert!(!ALL.is_empty(), "the texts could be read");
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn no_text_is_empty_or_too_long() {
    for (name, h) in ALL.iter() {
        let short = |what: &str, t: &str, most: usize| {
            assert!(!t.trim().is_empty() && t.trim() == t, "{name}: {what} is empty or has loose spaces");
            assert!(t.chars().count() <= most, "{name}: {what} has {} characters, at most {most}: {t}", t.chars().count());
        };
        short("about", &h.about, 140);
        for p in &h.parts {
            short(&p.name, &p.text, 140);
        }
        assert_eq!(h.example.is_empty(), no(name), "{name}: an example, unless it can't work here");
        if !no(name) {
            short("example", &h.example, 100);
            short("the example's sentence", &h.example_says, 140);
        }
    }
}

fn filled(cells: &Json) -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    for (cell, v) in cells.as_object().unwrap() {
        // A text that isn't a formula stays text, also when it looks like a number or a time.
        let input = v.as_str().map_or_else(|| v.to_string(), |t| if t.starts_with('=') { t.to_string() } else { format!("'{t}") });
        s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
    }
    s
}

/// Every example is worked out by our own engine on a filled sheet, and uses its function.
#[test]
fn every_example_gives_an_answer() {
    let sheets: Json = serde_json::from_str(include_str!("../../help/test-sheets.json")).unwrap();
    let at = sheets["formula_cell"].as_str().unwrap().to_string();
    let used: BTreeSet<&str> = ALL.values().filter(|h| !h.example.is_empty()).map(|h| h.sheet.as_str()).collect();
    let mut wrong = Vec::new();
    for sheet in used {
        let cells = &sheets["sheets"][sheet];
        assert!(cells.is_object(), "no test sheet called {sheet:?}");
        let mut s = filled(cells);
        for (name, h) in ALL.iter().filter(|(_, h)| h.sheet == sheet && !h.example.is_empty()) {
            if let Err(e) = s.execute("cell.set", json!({"cell": at, "input": h.example})) {
                wrong.push(format!("{name}: {} is refused: {e}", h.example));
                continue;
            }
            let uses = gridcraft_engine::formula::parse(h.example.trim_start_matches('=')).is_ok_and(|e| {
                let mut found = false;
                e.walk(&mut |e| found |= matches!(e, gridcraft_engine::formula::Expr::Call(n, _) if n == name));
                found
            });
            if !uses {
                wrong.push(format!("{name}: {} doesn't use it", h.example));
            }
            let v = s.active().unwrap().wb.active().unwrap().value(CellRef::parse(&at).unwrap());
            if matches!(v, Value::Error(_)) && !LATER.contains(&name.as_str()) {
                wrong.push(format!("{name}: {} gives {}", h.example, v.display()));
            }
            s.execute("edit.clearAll", json!({"range": at})).unwrap();
        }
    }
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

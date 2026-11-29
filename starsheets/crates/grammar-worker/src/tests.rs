use super::*;

fn british() -> Checker {
    Checker::new(Dialect::British)
}

fn marked(c: &mut Checker, text: &str) -> Vec<String> {
    c.check(text).iter().map(|f| text[f.start..f.end].to_string()).collect()
}

/// One table over real mistakes: each is found, and its first suggestion mends the sentence.
#[test]
fn mistakes_are_found_with_a_fix() {
    let mut c = british();
    for (text, mended) in [
        ("I could of gone to the shop yesterday.", "I could have gone to the shop yesterday."),
        ("Their going to the seaside tomorrow morning.", "They're going to the seaside tomorrow morning."),
        ("She wore a hat , and a scarf.", "She wore a hat, and a scarf."),
        ("He ate a apple before lunch.", "He ate an apple before lunch."),
    ] {
        let found = c.check(text);
        assert!(!found.is_empty(), "nothing found in {text:?}");
        let fixed = found.iter().any(|f| f.suggestions.iter().any(|s| format!("{}{}{}", &text[..f.start], s, &text[f.end..]) == mended));
        assert!(fixed, "{text:?}: no suggestion gives {mended:?}: {found:?}");
        for f in &found {
            assert!(f.fits(text) && !f.message.is_empty() && !f.message.contains('\n') && !f.rule.is_empty(), "{f:?}");
        }
    }
}

/// Correct British sentences stay clean: British spellings and past tenses, and the two rules
/// switched off for their false alarms (PronounVerbAgreement, CompoundNouns).
#[test]
fn correct_british_text_is_left_alone() {
    let mut c = british();
    for text in [
        "She learnt to drive in her mother's grey estate car.",
        "He spilt his tea and burnt the toast.",
        "We must book the garage before the car goes for its MOT.",
        "The colour of the theatre programme was organised by the centre.",
        "I realised that my neighbour had travelled to the harbour.",
    ] {
        assert_eq!(marked(&mut c, text), Vec::<String>::new(), "{text:?}: {:?}", c.check(text));
    }
}

/// Our own speller does spelling: a misspelt word is not a grammar finding. Style advice is off.
#[test]
fn no_spelling_and_no_style_advice() {
    let mut c = british();
    for text in ["The wrld is a strnge place to live in.", "All of the people came in order to see the show."] {
        assert_eq!(marked(&mut c, text), Vec::<String>::new(), "{text:?}: {:?}", c.check(text));
    }
}

/// Offsets are bytes of the text, also after characters longer than one byte.
#[test]
fn offsets_are_bytes() {
    let mut c = british();
    let text = "Café déjà vu: I could of gone.";
    let found = c.check(text);
    assert!(found.iter().any(|f| text[f.start..f.end].contains("of")), "{found:?}");
    assert!(found.iter().all(|f| f.fits(text)));
}

#[test]
fn empty_and_oversized_text_is_skipped() {
    let mut c = british();
    assert!(c.check("   ").is_empty());
    assert!(c.check(&"I could of gone. ".repeat(2000)).is_empty(), "over MAX_TEXT");
}

#[test]
fn a_removal_is_offered_as_the_neighbour_alone() {
    let chars: Vec<char> = "Go to the the shop".chars().collect();
    assert_eq!(with_neighbour(&chars, 10, 13), Some((6, 13, "the".to_string())));
    let chars: Vec<char> = "very good".chars().collect();
    assert_eq!(with_neighbour(&chars, 0, 4), Some((0, 9, "good".to_string())));
    assert_eq!(with_neighbour(&chars, 0, 9), None);
    let chars: Vec<char> = "a hat , and".chars().collect();
    assert_eq!(with_neighbour(&chars, 5, 6), Some((2, 6, "hat".to_string())));
    assert_eq!(with_neighbour(&[' ', ','], 0, 1), None);
}

/// The worker's whole job: request text in, reply text out, per dialect.
#[test]
fn answer_speaks_the_protocol() {
    let texts = vec!["I could of gone.".to_string(), "All is well.".to_string()];
    let reply = answer(&starbase_grammar::request_json(3, Dialect::British, &texts));
    let Some(starbase_grammar::Reply::Results { id, results }) = starbase_grammar::parse_reply(&reply) else { panic!("{reply}") };
    assert_eq!((id, results.len()), (3, 2));
    assert!(!results[0].is_empty() && results[1].is_empty(), "{results:?}");
    assert!(matches!(starbase_grammar::parse_reply(&answer("nonsense")), Some(starbase_grammar::Reply::Error(_))));
}

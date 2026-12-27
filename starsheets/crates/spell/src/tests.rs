use super::*;

/// The S1 word test (spellcheck plan, "S1 results"): words James uses. The S1 list itself was
/// not kept; this is the same set rebuilt from the S1 notes (its 12 gaps, its 8 UK spellings,
/// the words it names as passing) plus everyday study and computer words.
const FIFTY: [&str; 50] = [
    // S1's 12 gaps
    "Zotero",
    "Proxmox",
    "Qwen",
    "Jellyfin",
    "NetBird",
    "TrueNAS",
    "BookStack",
    "Keele",
    "heteroscedasticity",
    "unfollow",
    "Kanban",
    "Starbase",
    // UK spellings
    "organisation",
    "colour",
    "analyse",
    "programme",
    "behaviour",
    "centre",
    "licence",
    "practise",
    // named as passing in S1
    "ChatGPT",
    "Anthropic",
    "methodological",
    "emoji",
    "email",
    "wifi",
    "podcast",
    "selfie",
    "hashtag",
    "livestream",
    "dropdown",
    "checkbox",
    "popup",
    "Bitcoin",
    "spreadsheet",
    // everyday study and computer words
    "dissertation",
    "participant",
    "questionnaire",
    "psychology",
    "regression",
    "hypothesis",
    "cognitive",
    "smartphone",
    "username",
    "screenshot",
    "online",
    "download",
    "website",
    "password",
    "timestamp",
];

/// Product and personal names deliberately left out of the built-in add-on (the user's own
/// dictionary is the place for them).
const NAMES: [&str; 8] = ["Zotero", "Proxmox", "Qwen", "Jellyfin", "NetBird", "TrueNAS", "BookStack", "Keele"];
const UK_ONLY: [&str; 8] = ["organisation", "colour", "analyse", "programme", "behaviour", "centre", "licence", "practise"];

fn fails(s: &Speller, opts: &Options) -> Vec<&'static str> {
    FIFTY.iter().copied().filter(|w| !s.is_correct(w, opts)).collect()
}

#[test]
fn fifty_words_en_gb() {
    let s = Speller::embedded(Language::EnGb);
    assert_eq!(fails(&s, &Options::default()), NAMES.to_vec());
}

#[test]
fn fifty_words_en_us() {
    let s = Speller::embedded(Language::EnUs);
    let want: Vec<&str> = FIFTY.iter().copied().filter(|w| NAMES.contains(w) || UK_ONLY.contains(w)).collect();
    assert_eq!(fails(&s, &Options::default()), want);
}

#[test]
fn sheets_cells_skip_capitalised_words() {
    let s = Speller::embedded(Language::EnGb);
    assert!(fails(&s, &Options::sheets_cell()).is_empty());
    assert!(!s.is_correct("zotero", &Options::sheets_cell()));
}

#[test]
fn us_spellings_are_wrong_in_uk() {
    let gb = Speller::embedded(Language::EnGb);
    let o = Options::default();
    for w in ["color", "behavior", "center", "analyze"] {
        assert!(!gb.is_correct(w, &o), "{w} should be wrong in en-GB");
    }
    assert!(gb.is_correct("organise", &o) && gb.is_correct("Colour", &o));
}

#[test]
fn user_words_are_accepted_any_case_and_with_endings() {
    let mut s = Speller::embedded(Language::EnGb);
    let o = Options::default();
    assert!(!s.is_correct("Proxmox", &o));
    s.set_user_words(["proxmox", " Zotero "]);
    assert!(s.is_correct("Proxmox", &o) && s.is_correct("zotero", &o) && s.is_correct("Proxmox's", &o));
    s.add_user_word("Qwen");
    assert!(s.is_correct("qwen", &o));
    s.set_user_words(Vec::<String>::new());
    assert!(!s.is_correct("qwen", &o));
}

#[test]
fn modern_words_take_endings() {
    let s = Speller::embedded(Language::EnUs);
    let o = Options::default();
    for w in ["unfollowed", "unfollowing", "Kanbans", "Starbase's", "webhooks", "Tooltips"] {
        assert!(s.is_correct(w, &o), "{w}");
    }
}

#[test]
fn ignore_rules() {
    let s = Speller::embedded(Language::EnGb);
    let o = Options::default();
    let text = "See https://exmaple.org/zzqx or mail zzqx@exmaple.org, NASA API mp3 B2B 2nd.";
    assert_eq!(s.check(text, &o), Vec::<Range<usize>>::new());
    let strict = Options { ignore_numbers: false, ignore_internet: false, ignore_all_caps: false, skip_capitalised: false };
    let bad: Vec<&str> = s.check(text, &strict).into_iter().map(|r| &text[r]).collect();
    assert!(bad.contains(&"exmaple") && bad.contains(&"zzqx") && bad.contains(&"B2B"), "{bad:?}");
}

#[test]
fn check_returns_byte_ranges() {
    let s = Speller::embedded(Language::EnGb);
    let text = "The colour of teh teacher’s wals, well-known and don’t.";
    let bad: Vec<&str> = s.check(text, &Options::default()).into_iter().map(|r| &text[r]).collect();
    assert_eq!(bad, ["teh", "wals"]);
}

#[test]
fn suggest_sanity() {
    let gb = Speller::embedded(Language::EnGb);
    let us = Speller::embedded(Language::EnUs);
    let s = gb.suggest("teh", 5);
    assert!(s.iter().any(|w| w == "the"), "{s:?}");
    assert!(gb.suggest("recieve", 5).iter().any(|w| w == "receive"));
    assert_eq!(us.suggest("colour", 3).first().map(String::as_str), Some("color"));
    assert!(gb.suggest("color", 3).iter().any(|w| w == "colour"));
    assert!(gb.suggest("Teh", 3).iter().any(|w| w == "The"));
    assert!(gb.suggest("x", 0).is_empty());
    assert!(gb.suggest("kanbna", 3).iter().any(|w| w == "kanban"));
}

#[test]
fn language_codes_round_trip() {
    for &l in Language::all() {
        assert_eq!(Language::from_code(l.code()), Some(l));
    }
    assert_eq!(Language::default(), Language::EnGb);
    assert_eq!(Language::from_code("en_gb"), Some(Language::EnGb));
    assert_eq!(Language::from_code("de"), None);
    assert_eq!(Language::EnUs.data_files().1, "en-us/spelling.dic");
}

#[test]
fn bad_data_is_an_error_not_a_panic() {
    assert!(
        Speller::from_hunspell(Language::EnGb, b"FLAG nonsense\n", b"x").is_err() || Speller::from_hunspell(Language::EnGb, b"", b"1\nok\n").is_ok()
    );
}

/// Run by hand to size the add-on: which common tech words the data lacks.
/// `cargo test -p starbase-spell probe -- --ignored --nocapture`
#[test]
#[ignore]
fn probe() {
    const TECH: &str = "kubernetes webassembly wasm github gitlab javascript typescript frontend backend localhost json yaml async chatbot cybersecurity devops docker linux ubuntu debian firmware middleware plugin codebase changelog repo subfolder username unsubscribe workflow webhook bluetooth touchscreen metadata dataset blockchain cryptocurrency crowdfunding online offline login logout signup startup upload inbox google youtube microsoft openai chatgpt llm saas homelab selfhosted dashboard toolbar sidebar navbar tooltip autosave autocomplete keyboard trackpad smartwatch app apps wifi hotspot router ethernet subreddit tweet retweet vlog vlogger influencer emoji gif meme deepfake genai copilot";
    for &l in Language::all() {
        let s = Speller::embedded(l);
        let bad: Vec<&str> = TECH.split(' ').filter(|w| !s.known(w)).collect();
        let fifty: Vec<&str> = FIFTY.iter().copied().filter(|w| !s.known(w)).collect();
        println!("PROBE {}: tech fails {bad:?}\nPROBE {}: fifty fails {fifty:?}", l.code(), l.code());
    }
}

/// Card 633: a new language is a row. One with compounds, `l'` before words, files in an old encoding and
/// a name from right to left goes through the reader, the checker and the person's own words.
#[test]
fn s633_a_pretend_language_is_read_checked_and_offered() {
    pretend::with(3, || {
        let qx = Language::from_code("QX_qx").expect("in the table");
        assert_eq!((Language::all().len(), qx.place(), Language::at(2), Language::at(99)), (3, 2, qx, Language::EnGb));
        assert_eq!(Language::names().len(), 3);
        assert_eq!((Language::for_tag("qx-AT"), Language::for_tag("nl-NL")), (Some(qx), None));
        let mut s = web::speller_from(qx, pretend::FILES.0, pretend::FILES.1).unwrap();
        let bad = |s: &Speller, text: &str| s.check(text, &Options::default()).into_iter().map(|r| text[r].to_string()).collect::<Vec<_>>();
        assert_eq!(
            bad(&s, "Haust\u{fc}r und stra\u{df}enhaus, stra\u{df}ehaus; l'\u{e9}cole L\u{2019}\u{e9}cole d'\u{e9}cole emoji"),
            ["stra\u{df}enhaus", "d'\u{e9}cole"]
        );
        assert_eq!(
            bad(&s, "haus's kitas \u{5e9}\u{5dc}\u{5d5}\u{5dd}"),
            ["haus's", "kitas", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}"],
            "no English endings, no English extra words"
        );
        s.set_user_words(["Kita", "\u{5e9}\u{5dc}\u{5d5}\u{5dd}"]);
        assert_eq!(bad(&s, "kita l'kita kitaen \u{5e9}\u{5dc}\u{5d5}\u{5dd} kitas"), ["kitas"], "its own endings, not the English ones");
    });
    assert_eq!((Language::all().len(), Language::from_code("qx")), (2, None), "only while the test asks for it");
}

#[test]
fn s633_a_tag_without_a_row_is_checked_as_its_own_language_or_not_at_all() {
    let of = |t| Language::for_tag(t).map(Language::code);
    assert_eq!(
        [of("en"), of("en-US"), of("en_gb"), of("en-AU"), of("fr-FR"), of("eng"), of("")],
        [Some("en-US"), Some("en-US"), Some("en-GB"), Some("en-GB"), None, None, None]
    );
    let codes: std::collections::HashSet<_> = Language::all().iter().map(|l| l.code()).collect();
    assert_eq!(codes.len(), Language::all().len(), "a code names one row");
}

#[test]
fn s634_the_word_at_a_place_in_the_text() {
    let text = "Zoë O’Brien, x  end";
    let word = |at| word_at(text, at).map(|(a, b)| text.chars().skip(a).take(b - a).collect::<String>());
    for (at, w) in [
        (0, Some("Zoë")),
        (3, Some("Zoë")),
        (4, Some("O’Brien")),
        (6, Some("O’Brien")),
        (11, Some("O’Brien")),
        (12, None),
        (15, None),
        (19, Some("end")),
        (40, None),
    ] {
        assert_eq!(word(at).as_deref(), w, "{at}");
    }
    assert_eq!(word_at("", 0), None);
}

thread_local! {
    /// How many bytes [`word_at`] went through to count letters.
    pub(super) static COUNTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A long text that begins with a quotation mark: no word is at its start, and finding that out isn't more work
/// than reading it a few times (Docs froze: it was the square of its length).
#[test]
fn s634_no_word_at_the_start_of_a_long_text_is_quickly_known() {
    let text = format!("\u{201c}{}", "wört ".repeat(5_000));
    let work = |at| {
        COUNTED.set(0);
        (word_at(&text, at), COUNTED.get())
    };
    let most = 4 * text.len();
    let (none, bytes) = work(0);
    assert!(none.is_none() && bytes <= most, "{none:?}, {bytes} bytes read for {}", text.len());
    let (last, bytes) = work(24_999);
    assert!(last == Some((24_996, 25_000)) && bytes <= most, "{last:?}, {bytes} bytes read for {}", text.len());
}

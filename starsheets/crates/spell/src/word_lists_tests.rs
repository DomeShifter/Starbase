use super::*;

fn words(found: &Found) -> Vec<&str> {
    found.words.iter().map(String::as_str).collect()
}

#[test]
fn s634_text_is_split_into_single_words() {
    let f = split("Kanban\n kanban \nstarbase, Priya; New Malden\n\n123 -\u{a0}O\u{2019}Brien");
    assert_eq!(words(&f), ["Kanban", "starbase", "Priya", "New", "Malden", "O\u{2019}Brien"]);
    assert_eq!(f.unfit, 2, "a number and a dash are no words");
    assert_eq!(split(&"x".repeat(65)), Found { words: vec![], unfit: 1 });
    assert_eq!(split(" , "), Found::default());
}

#[test]
fn s634_a_dictionary_file_loses_its_count_and_its_flags() {
    let dic = "\u{feff}3\nFenwick/MS\nand\\/or\nnite/A\tpo:noun ph:night\n";
    assert_eq!(words(&from_file("en.dic", dic.as_bytes()).unwrap()), ["Fenwick", "and/or", "nite"]);
    assert_eq!(words(&from_file("list.txt", b"2\nkita/X\n").unwrap()), ["kita"], "known by its count too");
    assert_eq!(words(&from_file("CUSTOM.DIC", b"NHS\nkita/X\n").unwrap()), ["NHS", "kita"], "and by its name");
    assert_eq!(words(&from_file("list.txt", b"and/or\n").unwrap()), ["and/or"], "a plain list has no flags");
}

#[test]
fn s634_a_file_is_read_in_utf_8_and_utf_16() {
    let text = "Zoë\nOkonkwo\n";
    let le: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let be: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    for bytes in [text.as_bytes().to_vec(), [vec![0xFF, 0xFE], le.clone()].concat(), [vec![0xFE, 0xFF], be.clone()].concat(), le, be] {
        assert_eq!(words(&from_file("a.txt", &bytes).unwrap()), ["Zoë", "Okonkwo"], "{bytes:?}");
    }
}

#[test]
fn s634_a_file_without_words_says_why() {
    assert!(from_file("old.dic", b"Zo\xEB\n").unwrap_err().contains("UTF-8"), "never half of it, with wrong letters");
    assert!(from_file("a.png", b"\x89PNG\r\n\0\0").is_err());
    assert!(from_file("a.txt", b"").unwrap_err().contains("no words"));
    assert!(from_file("a.txt", b"12\n13\n").unwrap_err().contains("no words"));
    assert!(from_file("a.txt", &vec![b'a'; MAX_FILE + 1]).unwrap_err().contains("too large"));
}

#[test]
fn s634_what_is_exported_can_be_imported() {
    let list = ["Fenwick", "Zoë", "O\u{2019}Brien", "NHS"].map(String::from);
    assert_eq!(from_file("my-dictionary.txt", &to_file(&list)).unwrap().words, list);
}

#[test]
fn s634_finding_and_sorting_ignore_accents_and_capitals() {
    for (word, plain) in [("Zoë", "zoe"), ("Łódź", "lodz"), ("Ærø", "aero"), ("Straße", "strasse"), ("O\u{2019}Brien", "o'brien"), ("NHS", "nhs")]
    {
        assert_eq!(fold(word), plain);
    }
}

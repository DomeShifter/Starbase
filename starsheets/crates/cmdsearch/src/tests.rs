use super::*;

fn cmds() -> Vec<Command> {
    vec![
        Command::new("a", "File › Open", "Ctrl+O"),
        Command::new("b", "Format › Bold", "Ctrl+B"),
        Command::new("c", "Format › Italic", "Ctrl+I"),
        Command::new("d", "View › Full screen", ""),
    ]
}

fn labels(v: Vec<&Command>) -> Vec<&str> {
    v.into_iter().map(|c| c.label.as_str()).collect()
}

#[test]
fn empty_query_lists_everything_recent_first() {
    let c = cmds();
    assert_eq!(labels(filter(&c, &[], "", Mode::Search)).len(), 4);
    let r = vec!["d".to_owned(), "b".to_owned()];
    assert_eq!(labels(filter(&c, &r, "", Mode::Search)), ["View › Full screen", "Format › Bold", "File › Open", "Format › Italic"]);
}

#[test]
fn typing_filters_by_words_or_keys() {
    let c = cmds();
    assert_eq!(labels(filter(&c, &[], "bold", Mode::Search)), ["Format › Bold"]);
    assert_eq!(labels(filter(&c, &[], "format", Mode::Search)).len(), 2);
    assert_eq!(labels(filter(&c, &[], "ctrl i", Mode::Search)), ["Format › Italic"]);
    assert!(filter(&c, &[], "zzz", Mode::Search).is_empty());
}

#[test]
fn shortcut_list_holds_only_commands_with_keys() {
    let c = cmds();
    assert_eq!(filter(&c, &[], "", Mode::Shortcuts).len(), 3);
}

#[test]
fn running_a_command_makes_it_the_newest_recent_and_the_list_is_capped() {
    let mut p = Palette::default();
    for i in 0..12 {
        p.note_run(&format!("x{i}"));
    }
    p.note_run("x5");
    assert_eq!(p.recents()[0], "x5");
    assert_eq!(p.recents().len(), KEEP_RECENT);
    assert_eq!(p.recents().iter().filter(|r| *r == "x5").count(), 1);
}

#[test]
fn keys_read_spaced() {
    assert_eq!(spaced("Ctrl+Shift+V"), "Ctrl + Shift + V");
    assert_eq!(spaced("Ctrl++"), "Ctrl + +");
    assert_eq!(spaced(""), "");
}

#[test]
fn state_reports_what_is_listed() {
    let c = cmds();
    let mut p = Palette::default();
    assert!(!p.state(&c).open);
    p.open(Mode::Search);
    p.note_run("c");
    let s = p.state(&c);
    assert!(s.open && s.results[0] == "Format › Italic" && s.mode == "search");
}

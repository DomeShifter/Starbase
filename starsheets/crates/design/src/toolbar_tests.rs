use super::*;

fn seen(t: &'static Tool, line: bool) -> Seen<'static> {
    Seen { name: t.row.name, icon: t.row.icon, keys: t.keys("Slides"), line }
}

/// Every shared button in its order, with a line before each group.
fn all() -> Vec<Seen<'static>> {
    let of =
        |(g, tools): (usize, &&'static [&'static Tool])| tools.iter().enumerate().map(move |(i, t)| seen(t, g > 0 && i == 0)).collect::<Vec<_>>();
    GROUPS.iter().enumerate().flat_map(of).collect()
}

fn says(rows: &[Seen], missing: &[&str]) -> String {
    check("Slides", rows, missing).join(" | ")
}

#[test]
fn the_shared_buttons_have_one_name_an_icon_and_a_sentence() {
    let tools: Vec<&Tool> = GROUPS.iter().flat_map(|g| g.iter().copied()).collect();
    for (i, t) in tools.iter().enumerate() {
        assert!(!t.row.icon.is_empty() && t.row.tip.ends_with('.'), "{t:?}");
        assert!(tools[i + 1..].iter().all(|o| o.row.name != t.row.name), "{t:?} twice");
        // A row that a menu has too is the same row there.
        assert_eq!(menus::icon(t.menu, t.row.name), (!t.menu.is_empty()).then_some(t.row.icon), "{t:?}");
    }
}

#[test]
fn the_check_passes_the_shared_order_with_an_apps_own_buttons() {
    let mut rows = all();
    assert_eq!(says(&rows, &[]), "");
    let own = Seen { name: "New slide", icon: "add", keys: "", line: false };
    rows[0].line = true;
    rows.insert(0, own);
    rows.insert(6, Seen { line: true, ..own });
    assert_eq!(says(&rows, &[]), "", "before Undo and between two groups");
}

#[test]
fn the_check_names_what_is_wrong() {
    let mut rows = all();
    rows.swap(0, 1);
    assert_eq!(says(&rows, &[]), "\"Redo\" stands before \"Undo\"");
    let mut rows = all();
    let bold = rows.iter().position(|s| s.name == "Bold").unwrap_or(0);
    rows[bold].icon = "add";
    rows[bold].keys = "Ctrl+Alt+B";
    assert_eq!(says(&rows, &[]), "\"Bold\" has the icon add, not format_bold | \"Bold\" shows the keys \"Ctrl+Alt+B\", not \"Ctrl+B\"");
    rows = all();
    rows[bold].line = false;
    rows[bold + 1].line = true;
    assert_eq!(says(&rows, &[]), "no line between \"Increase font size\" and \"Bold\" | a line between \"Bold\" and \"Italic\"");
    rows = all();
    let twice = rows[bold];
    rows.push(twice);
    assert!(says(&rows, &[]).contains("\"Bold\" is there twice"));
    rows = all();
    rows.remove(bold + 1);
    assert_eq!(says(&rows, &[]), "\"Italic\" is missing");
    assert_eq!(says(&rows, &["Italic"]), "");
    assert_eq!(says(&all(), &["Italic"]), "\"Italic\" is there, so take it off the list of missing buttons");
}

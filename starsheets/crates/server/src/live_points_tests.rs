//! Card 401: a paste made offline goes in when the room it was made in is gone but the file still
//! holds exactly what it was made on; never when the contents differ.
use super::*;

/// A folder with one spreadsheet of this kind.
fn folder_of(kind: &str) -> std::path::PathBuf {
    let dir = folder();
    if kind == "csv" {
        std::fs::remove_file(dir.join("t.xlsx")).unwrap();
        std::fs::write(dir.join("t.csv"), "x,b\n1,2\n").unwrap();
    }
    dir
}

/// Comes back with a paste made on revision `base`; whether the server took it.
fn back(app: &Shared, file: &str, conn: &str, base: u64) -> bool {
    let mut t = join_as(app, file, conn, "tab", None, true);
    t.session.sync_log = None;
    t.session.execute("edit.copy", json!({"range": "A1"})).unwrap();
    t.session.sync_log = Some(Vec::new());
    t.seq = base;
    edit(app, file, &mut t, "edit.paste", json!({"at": "D4"}));
    loop {
        match next(&mut t) {
            ToClient::Applied { client, cseq, .. } if client == t.name && cseq == t.cseq => return true,
            ToClient::Rejected { cseq, .. } if cseq == t.cseq => return false,
            _ => {}
        }
    }
}

/// Joins, types when `types`, waits until that is saved; the revision heard of last.
fn worked(app: &Shared, file: &str, conn: &str, types: bool) -> u64 {
    let mut a = join_as(app, file, conn, "tab", None, true);
    if types {
        edit(app, file, &mut a, "cell.set", json!({"cell": "B1", "input": conn}));
        take_applied(&mut a);
        saved(&mut a);
    }
    a.seq
}

/// As a release does it: everything is saved, and another server opens the folder.
fn restarted(app: &Shared, dir: &Path) -> (Shared, String) {
    app.rooms.stop(app, Duration::from_secs(30));
    serve(dir)
}

#[test]
fn points_alone_and_offline_while_the_room_closed() {
    for kind in ["xlsx", "csv"] {
        let (app, file) = serve(&folder_of(kind));
        let base = worked(&app, &file, "c1", true);
        leave(&app, &file, "c1");
        let end = Instant::now() + Duration::from_secs(60);
        while app.rooms.open_count() > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(app.rooms.open_count(), 0, "the room closed");
        assert!(back(&app, &file, "c2", base), "{kind}");
    }
}

#[test]
fn points_alone_and_offline_over_restarts() {
    for (kind, types) in [("xlsx", true), ("xlsx", false), ("csv", true), ("csv", false)] {
        let dir = folder_of(kind);
        let (app, file) = serve(&dir);
        let base = worked(&app, &file, "c1", types);
        let (app, file) = restarted(&app, &dir);
        // Somebody looks at it, and it starts again: the contents are still the same.
        let looked = join(&app, &file, "ben").seq;
        assert_ne!(looked, base);
        let (app, file) = restarted(&app, &dir);
        assert!(back(&app, &file, "c2", base), "{kind}, typed: {types}");
        // It went in: what somebody made on the copy before it is late now.
        let mut ben = join(&app, &file, "ben");
        ben.seq = looked;
        edit(&app, &file, &mut ben, "home.autofitColumnWidth", json!({"cols": "A:B"}));
        assert!(matches!(next(&mut ben), ToClient::Rejected { .. }), "{kind}, typed: {types}");
    }
}

/// Unsaved when the server stops: the stop saves it, so it is still what she made the paste on.
#[test]
fn points_a_release_right_after_typing() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B1", "input": "1"}));
    take_applied(&mut a);
    let (app, file) = restarted(&app, &dir);
    assert!(back(&app, &file, "c2", a.seq));
}

/// A refusal changes nothing in the file: what was made after hearing it still fits.
#[test]
fn points_after_a_refusal() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let start = worked(&app, &file, "c1", false);
    let mut ben = join(&app, &file, "ben");
    edit(&app, &file, &mut ben, "cell.set", json!({"cell": "C1", "input": "ben"}));
    take_applied(&mut ben);
    saved(&mut ben);
    assert!(!back(&app, &file, "c2", start), "late");
    let heard = join(&app, &file, "ada").seq;
    let (app, file) = restarted(&app, &dir);
    assert!(back(&app, &file, "c3", heard));
}

#[test]
fn points_somebody_elses_change_in_between_refuses() {
    for kind in ["xlsx", "csv"] {
        let dir = folder_of(kind);
        let (app, file) = serve(&dir);
        let base = worked(&app, &file, "c1", true);
        let (app, file) = restarted(&app, &dir);
        let mut ben = join(&app, &file, "ben");
        edit(&app, &file, &mut ben, "cell.set", json!({"cell": "C1", "input": "ben"}));
        take_applied(&mut ben);
        assert!(!back(&app, &file, "c2", base), "{kind}: in the room he changed it in");
        saved(&mut ben);
        let (app, file) = restarted(&app, &dir);
        assert!(!back(&app, &file, "c3", base), "{kind}: and in the next");
    }
}

/// The file as Excel would leave it: other contents, our hidden section kept.
fn outside_edit(dir: &Path) {
    let mut s = Session::new();
    let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
    s.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
    s.execute("cell.set", json!({"cell": "C1", "input": "excel"})).unwrap();
    let wb = s.active().unwrap().wb.clone();
    std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap()).unwrap();
}

#[test]
fn points_an_edit_outside_in_between_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let base = worked(&app, &file, "c1", true);
    app.rooms.stop(&app, Duration::from_secs(30));
    outside_edit(&dir);
    let (app, file) = serve(&dir);
    assert!(!back(&app, &file, "c2", base));
}

/// The same while the room is open: it reads the file again, and closes.
#[test]
fn points_an_edit_outside_an_open_room_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let base = worked(&app, &file, "c1", true);
    let mut ben = join(&app, &file, "ben");
    outside_edit(&dir);
    while !matches!(next(&mut ben), ToClient::Reset { .. }) {}
    assert!(!back(&app, &file, "c2", base));
    let now = join(&app, &file, "ada").seq;
    let (app, file) = restarted(&app, &dir);
    let same = killed(&dir);
    assert!(back(&app, &file, "c3", now), "what was made on their version fits it");
    let (app, file) = serve(&same);
    assert!(!back(&app, &file, "c4", base));
}

#[test]
fn points_a_restored_version_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    worked(&app, &file, "c1", true);
    let older = std::fs::read(dir.join("t.xlsx")).unwrap();
    let base = worked(&app, &file, "c2", true);
    app.rooms.stop(&app, Duration::from_secs(30));
    std::fs::write(dir.join("t.xlsx"), older).unwrap();
    let (app, file) = serve(&dir);
    assert!(!back(&app, &file, "c3", base));
}

/// The server was killed with a change she heard of not saved: the file is older than her copy.
#[test]
fn points_a_change_lost_with_the_server_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    worked(&app, &file, "c1", true);
    let mut a = join_as(&app, &file, "c2", "tab", None, true);
    let now = killed(&dir);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B2", "input": "lost"}));
    take_applied(&mut a);
    let (app, file) = serve(&now);
    assert!(!back(&app, &file, "c3", a.seq));
}

/// What the server noted can't be read, or belongs to other contents: refused.
#[test]
fn points_unreadable_notes_refuse() {
    for bad in ["", "{", "{\"sha\": 3, \"revs\": 4}", "{\"revs\": [REV]}", "{\"sha\": \"0\", \"revs\": [REV]}"] {
        let dir = folder();
        let (app, file) = serve(&dir);
        let base = worked(&app, &file, "c1", true);
        app.rooms.stop(&app, Duration::from_secs(30));
        std::fs::write(dir.join(".starsheets/versions").join(&file).join("live.json"), bad.replace("REV", &base.to_string())).unwrap();
        let (app, file) = serve(&dir);
        assert!(!back(&app, &file, "c2", base), "{bad}");
    }
}

/// A tab with the web app's own queue of waiting changes.
struct Real {
    rx: UnboundedReceiver<String>,
    conn: String,
    session: Session,
    queue: sync::queue::Queue,
    online: bool,
    said: String,
}

impl Real {
    fn new() -> Real {
        let mut session = Session::new();
        session.execute("file.new", json!({})).unwrap();
        session.sync_log = Some(Vec::new());
        Real { rx: unbounded_channel().1, conn: String::new(), session, queue: Default::default(), online: false, said: String::new() }
    }

    /// Joins as this connection and hears its Welcome.
    fn joins(&mut self, app: &Shared, file: &str, conn: &str) {
        let (out, rx) = unbounded_channel();
        (self.rx, self.conn) = (rx, conn.into());
        app.rooms.send(
            app,
            file,
            RoomMsg::Join { client: conn.into(), tab: "tab".into(), user: None, can_edit: true, out, have: None, last: None, line: None },
        );
        self.hears(app, file, |m| matches!(m, ToClient::Welcome { .. }));
    }

    fn cut(&mut self, app: &Shared, file: &str) {
        leave(app, file, &self.conn);
        self.online = false;
        self.queue.closed(1006);
    }

    /// Runs a command and sends what it is, as the web app does.
    fn does(&mut self, app: &Shared, file: &str, id: &str, p: serde_json::Value) {
        self.session.execute(id, p).unwrap();
        let steps = self.session.sync_log.replace(Vec::new()).unwrap();
        let doc = self.session.active().unwrap().uid;
        for st in self.queue.merge_resizes(steps, doc, false) {
            let heard = self.queue.step(&mut self.session, st, self.online);
            self.sends(app, file, heard.send);
        }
    }

    fn pastes(&mut self, app: &Shared, file: &str, at: &str) {
        self.session.sync_log = None;
        self.session.execute("edit.copy", json!({"range": "A1"})).unwrap();
        self.session.sync_log = Some(Vec::new());
        self.does(app, file, "edit.paste", json!({"at": at}));
    }

    fn sends(&self, app: &Shared, file: &str, send: Vec<ToServer>) {
        for msg in send {
            app.rooms.send(app, file, RoomMsg::From { client: self.conn.clone(), msg });
        }
    }

    /// Takes messages up to one that `is` it, and does with each what the web app does.
    fn hears(&mut self, app: &Shared, file: &str, is: impl Fn(&ToClient) -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let Ok(m) = self.rx.try_recv() else {
                assert!(Instant::now() < end, "nothing from the server");
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let m: ToClient = serde_json::from_str(&m).unwrap();
            let last = is(&m);
            let s = &mut self.session;
            let send = match m {
                ToClient::Welcome { seq, workbook, done, .. } => {
                    self.online = true;
                    let wb = sync::workbook_from_json(&workbook.expect("whole"), None).unwrap();
                    self.queue.welcome(s, seq, Arc::new(wb), &done).send
                }
                ToClient::Applied { seq, client, cseq, change, .. } => self.queue.applied(s, seq, client == self.conn, cseq, &change).send,
                ToClient::Rejected { cseq, why } => {
                    if let Some((_, undone)) = self.queue.rejected(s, cseq) {
                        self.said += &undone.text(&why, false).unwrap_or_default();
                    }
                    Vec::new()
                }
                ToClient::NeedState { cseq } => self.queue.need_state(cseq).send,
                _ => Vec::new(),
            };
            self.sends(app, file, send);
            if last {
                return;
            }
        }
    }

    /// Until nothing waits.
    fn settles(&mut self, app: &Shared, file: &str) {
        while !self.queue.is_empty() {
            self.hears(app, file, |m| matches!(m, ToClient::Applied { .. } | ToClient::Rejected { .. }));
        }
    }

    /// Whether each of her pastes is in the file, or named in a box.
    fn nothing_vanished(&self, app: &Shared, file: &str, pastes: [&str; 2]) {
        let wb = app.rooms.live_workbook(file).unwrap();
        for at in pastes {
            let there = !matches!(wb.sheets[0].value(gridcraft_engine::core::CellRef::parse(at).unwrap()), gridcraft_engine::core::Value::Empty);
            assert_ne!(there, self.said.contains(at), "{at}, said: {:?}", self.said);
        }
        assert_eq!(sync::fingerprint(&self.session.active().unwrap().wb), sync::fingerprint(&wb), "her screen is the file");
    }
}

/// Back after a restart, she pastes something else before the server has said that the first one,
/// made offline, went in.
#[test]
fn points_a_second_paste_before_the_answer_never_wipes_the_first() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut ada = Real::new();
    ada.joins(&app, &file, "c1");
    ada.cut(&app, &file);
    ada.pastes(&app, &file, "D4");
    let (app, file) = restarted(&app, &dir);
    ada.joins(&app, &file, "c2");
    ada.pastes(&app, &file, "F1");
    ada.settles(&app, &file);
    ada.nothing_vanished(&app, &file, ["D4", "F1"]);
    assert!(!ada.said.contains("D4"), "the first went in: {}", ada.said);
}

/// The same without a cut: values from another file arrive while a paste is on its way.
#[test]
fn points_a_second_paste_after_an_import_never_wipes_the_first() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut ada = Real::new();
    ada.joins(&app, &file, "c1");
    ada.does(&app, &file, "cell.set", json!({"cell": "H1", "input": "=IMPORTRANGE(\"nosuchfile\",\"A1:A1\")"}));
    ada.hears(&app, &file, |m| matches!(m, ToClient::Applied { client, .. } if client.is_empty()));
    let results = vec![("nosuchfile".to_string(), "A1:A1".to_string(), Ok(json!([["new"]])))];
    app.rooms.send(&app, &file, RoomMsg::Imports { results, asked: u64::MAX, chain: Vec::new() });
    ada.pastes(&app, &file, "D4");
    ada.hears(&app, &file, |m| matches!(m, ToClient::Applied { client, .. } if client.is_empty()));
    ada.pastes(&app, &file, "F1");
    ada.settles(&app, &file);
    ada.nothing_vanished(&app, &file, ["D4", "F1"]);
}

/// Clip has no place in an .xlsx, so the styles after it get other numbers when the file is opened
/// again. The sheets she did not touch keep their formats when her paste, made on the old numbers,
/// arrives.
#[test]
fn points_a_paste_never_changes_the_formats_of_another_sheet() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut ada = Real::new();
    ada.joins(&app, &file, "c1");
    ada.does(&app, &file, "home.insertSheet", json!({"name": "Two"}));
    ada.does(&app, &file, "cell.set", json!({"cell": "B1", "input": "45000"}));
    ada.does(&app, &file, "sheet.activate", json!({"sheet": "Sheet1"}));
    ada.does(&app, &file, "home.wrapText", json!({"range": "A1", "on": false, "clip": true}));
    ada.does(&app, &file, "sheet.activate", json!({"sheet": "Two"}));
    ada.does(&app, &file, "home.numberFormat", json!({"range": "B1", "code": "yyyy-mm-dd"}));
    ada.does(&app, &file, "home.bold", json!({"range": "B2"}));
    ada.does(&app, &file, "sheet.activate", json!({"sheet": "Sheet1"}));
    ada.settles(&app, &file);
    let format = |app: &Shared, file: &str| {
        let wb = app.rooms.live_workbook(file).unwrap();
        wb.styles.get(wb.sheets[1].style_id(gridcraft_engine::core::CellRef::parse("B1").unwrap())).num_fmt.as_str().to_string()
    };
    assert_eq!(format(&app, &file), "yyyy-mm-dd");
    ada.cut(&app, &file);
    ada.pastes(&app, &file, "D4");
    let (app, file) = restarted(&app, &dir);
    ada.joins(&app, &file, "c2");
    ada.settles(&app, &file);
    assert_eq!(format(&app, &file), "yyyy-mm-dd");
}

/// Until its room closed.
fn closes(app: &Shared) {
    let end = Instant::now() + Duration::from_secs(60);
    while app.rooms.open_count() > 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(app.rooms.open_count(), 0, "the room closed");
}

/// The first save of a new spreadsheet, or of one from a template, links its font to the theme: it
/// looks the same, so a paste made offline goes in.
#[test]
fn points_alone_and_offline_in_a_new_spreadsheet() {
    use starbase_templates::{ALL, Kind, blank, bytes};
    let mut files = vec![("new", blank(Kind::Spreadsheet))];
    files.extend(ALL.iter().filter(|t| t.kind == Kind::Spreadsheet).map(|t| (t.key, bytes(t.key).unwrap())));
    assert!(files.len() > 1, "the templates too");
    let open: Vec<_> = files
        .into_iter()
        .map(|(what, contents)| {
            let dir = folder();
            std::fs::write(dir.join("t.xlsx"), contents).unwrap();
            let (app, file) = serve(&dir);
            let mut ada = Real::new();
            ada.joins(&app, &file, "c1");
            ada.does(&app, &file, "cell.set", json!({"cell": "A1", "input": "x"}));
            ada.settles(&app, &file);
            ada.cut(&app, &file);
            ada.pastes(&app, &file, "Z50");
            (what, app, file, ada)
        })
        .collect();
    for (what, app, file, mut ada) in open {
        closes(&app);
        ada.joins(&app, &file, "c2");
        ada.settles(&app, &file);
        assert_eq!(ada.said, "", "{what}");
        ada.nothing_vanished(&app, &file, ["Z50", "Z50"]);
    }
}

/// Two styles that differ only in the font's link to the theme. The link is written only for the
/// theme's own font: with any other font the two are one when the file is read again, and the
/// styles after them get other numbers.
#[test]
fn points_two_styles_that_become_one_refuse() {
    for one in [true, false] {
        let dir = folder();
        let (app, file) = serve(&dir);
        let mut ada = Real::new();
        ada.joins(&app, &file, "c1");
        let themes = ada.session.active().unwrap().wb.theme.minor_font.clone();
        assert_ne!(themes, "Arial");
        let font = if one { "Arial".to_string() } else { themes };
        ada.does(&app, &file, "home.insertSheet", json!({"name": "Two"}));
        ada.does(&app, &file, "cell.set", json!({"cell": "B1", "input": "45000"}));
        for (cell, minor) in [("A1", true), ("A2", false)] {
            ada.does(&app, &file, "home.formatCells", json!({"range": cell, "style": {"font": {"name": font, "bold": true, "minor": minor}}}));
        }
        ada.does(&app, &file, "home.numberFormat", json!({"range": "B1", "code": "yyyy-mm-dd"}));
        ada.does(&app, &file, "sheet.activate", json!({"sheet": "Sheet1"}));
        ada.settles(&app, &file);
        let look = |app: &Shared| {
            let wb = app.rooms.live_workbook(&file).unwrap();
            let b1 = wb.sheets[1].style_id(gridcraft_engine::core::CellRef::parse("B1").unwrap());
            (wb.styles.len(), wb.styles.get(b1).num_fmt.as_str().to_string())
        };
        let before = look(&app);
        ada.cut(&app, &file);
        ada.pastes(&app, &file, "D4");
        let (app, _) = restarted(&app, &dir);
        join(&app, &file, "ben");
        assert_eq!(look(&app).0, before.0 - usize::from(one), "{font}: styles after reading it again");
        ada.joins(&app, &file, "c2");
        ada.settles(&app, &file);
        assert_eq!(look(&app).1, "yyyy-mm-dd", "{font}");
        assert_eq!(ada.said.contains("To paste again: D4"), one, "{font}: {}", ada.said);
    }
}

//! Card 529: a value (formula, format, fill, row) entered while the server hasn't confirmed it, and
//! somebody else moves the cells meanwhile. It must land where it was meant, or not go in and be said.
//! Both people are the real queue (sync/src/queue.rs) and session, on a real room. The measure: the file
//! is as if Ada's change had come first; anything else, unless she was told, is a wrong place.
use std::collections::BTreeMap;

use super::*;
use sync::queue::{Heard, Queue};

struct Person {
    s: Session,
    q: Queue,
    conn: String,
    rx: UnboundedReceiver<String>,
    online: bool,
    /// Made, and still on the slow line to the server.
    held: Vec<ToServer>,
    said: Vec<String>,
}

type Steps = Vec<(&'static str, serde_json::Value)>;

fn new_session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s
}

/// Rows r1 to r6 on two sheets: a name, a number, a formula on the number.
fn start() -> Session {
    let mut s = new_session();
    s.execute("home.insertSheet", json!({})).unwrap();
    for sheet in [1, 0] {
        s.execute("sheet.activate", json!({ "sheet": sheet })).unwrap();
        for r in 1..=6 {
            let name = if sheet == 0 { "r" } else { "other" };
            for (cell, input) in [(format!("A{r}"), format!("{name}{r}")), (format!("B{r}"), r.to_string()), (format!("C{r}"), format!("=B{r}*10"))] {
                s.execute("cell.set", json!({ "cell": cell, "input": input })).unwrap();
            }
        }
    }
    s
}

fn serve(s: &Session) -> (Shared, String) {
    let dir = crate::testapp::temp_folder("starsheets-late-value");
    std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap()).unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let id = store.synced_index().unwrap().keys().next().unwrap().clone();
    (Arc::new(App::for_test(store).base(dir).location(String::new()).auth(false).build()), id)
}

impl Person {
    fn new(app: &Shared, file: &str, name: &str) -> Person {
        let mut p = Person {
            s: new_session(),
            q: Queue::default(),
            conn: String::new(),
            rx: unbounded_channel().1,
            online: false,
            held: vec![],
            said: vec![],
        };
        p.s.sync_log = Some(Vec::new());
        p.joins(app, file, name);
        p
    }

    fn joins(&mut self, app: &Shared, file: &str, name: &str) {
        self.conn = format!("{name}-{}", self.conn.len());
        let (out, rx) = unbounded_channel();
        self.rx = rx;
        app.rooms.send(app, file, RoomMsg::Join { client: self.conn.clone(), tab: name.into(), user: None, can_edit: true, out, have: None });
        self.settle(app, file);
        assert!(self.online, "{name} got a Welcome");
    }

    /// The connection is lost, whatever was on its way to her included.
    fn drops(&mut self, app: &Shared, file: &str) {
        leave(app, file, &self.conn);
        self.rx = unbounded_channel().1;
        self.q.closed(0); // MAIN
        self.held.clear();
        self.online = false;
    }

    fn does(&mut self, steps: &Steps) {
        for (id, p) in steps {
            self.s.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
            let log = self.s.sync_log.replace(Vec::new()).unwrap();
            for st in self.q.merge_resizes(log, 0, false) {
                let heard = self.q.step(&mut self.s, st, self.online);
                self.hears(heard);
            }
        }
    }

    fn hears(&mut self, heard: Heard) {
        self.said.extend(heard.says(None).map(|(_, text)| text)); // MAIN
        if self.online {
            self.held.extend(heard.send);
        }
    }

    /// What she sent arrives, and she hears everything there is, until nothing more comes.
    fn settle(&mut self, app: &Shared, file: &str) {
        loop {
            let mut quiet = self.held.is_empty();
            for msg in std::mem::take(&mut self.held) {
                app.rooms.send(app, file, RoomMsg::From { client: self.conn.clone(), msg });
            }
            app.rooms.live_workbook(file).expect("the room answers");
            while let Ok(m) = self.rx.try_recv() {
                quiet = false;
                self.message(serde_json::from_str(&m).unwrap());
            }
            if quiet {
                return;
            }
        }
    }

    fn message(&mut self, m: ToClient) {
        match m {
            ToClient::Welcome {
                seq,
                workbook,
                done, // MAIN
                ..
            } => {
                self.online = true;
                let wb = Arc::new(sync::workbook_from_json(&workbook.expect("the workbook"), None).unwrap());
                let heard = self.q.welcome(&mut self.s, seq, wb, &done);
                self.hears(heard);
            }
            ToClient::Applied { seq, client, cseq, change } => {
                let heard = self.q.applied(&mut self.s, seq, client == self.conn, cseq, &change);
                assert!(heard.problem.is_none(), "{:?}", heard.problem);
                self.hears(heard);
            }
            ToClient::Rejected { cseq, why } => {
                if let Some((heard, undone)) = self.q.rejected(&mut self.s, cseq) {
                    self.said.extend(undone.text(&why, false));
                    self.hears(heard);
                }
            }
            ToClient::NeedState { cseq } => {
                let heard = self.q.need_state(cseq);
                self.hears(heard);
            }
            ToClient::Undone { cseq, why } => self.said.extend(self.q.undone(cseq, why)), // MAIN
            ToClient::Reset { .. } => panic!("the whole file again"),
            _ => {}
        }
    }
}

/// Every cell by sheet name and address: value, formula, bold.
fn shows(wb: &Workbook) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for sh in &wb.sheets {
        for (r, c) in (1..=14).flat_map(|r| ('A'..='K').map(move |c| (r, c))) {
            let at = gridcraft_engine::core::CellRef::parse(&format!("{c}{r}")).unwrap();
            let Some(cell) = sh.cell(at) else { continue };
            let bold = wb.styles.iter().any(|(id, st)| id == cell.style && st.font.bold);
            let value = sh.value(at).to_text().unwrap_or_else(|e| format!("{e:?}"));
            let formula = cell.formula.as_ref().map(|_| "=").unwrap_or_default();
            let text = format!("{formula}{value}{}", if bold { "*" } else { "" });
            if !text.is_empty() {
                all.insert(format!("{}!{c}{r:02}", sh.name), text);
            }
        }
    }
    all
}

fn differ(want: &BTreeMap<String, String>, got: &BTreeMap<String, String>) -> Vec<String> {
    let mut at: Vec<&String> = want.keys().chain(got.keys()).collect();
    at.sort();
    at.dedup();
    let show = |m: &BTreeMap<String, String>, k: &String| m.get(k).cloned().unwrap_or("-".into());
    at.into_iter().filter(|k| want.get(*k) != got.get(*k)).map(|k| format!("{k} {}->{}", show(want, k), show(got, k))).collect()
}

/// What Ada does to the row of r3, which is row `r` for her.
fn ada_does(r: usize) -> Vec<(&'static str, Steps)> {
    let one = |id: &'static str, p: serde_json::Value| vec![(id, p)];
    let b = format!("B{r}");
    vec![
        ("value", one("cell.set", json!({ "cell": b, "input": "777" }))),
        ("value in an empty cell", one("cell.set", json!({ "cell": format!("E{r}"), "input": "777" }))),
        ("formula", one("cell.set", json!({ "cell": format!("E{r}"), "input": format!("=B{r}*100") }))),
        ("bold", one("home.bold", json!({ "range": b, "on": true }))),
        ("cleared", one("edit.clearContents", json!({ "range": b }))),
        ("fill down 2", one("edit.fillDown", json!({ "range": format!("B{r}:B{}", r + 1) }))),
        ("own row in", one("home.insertRows", json!({ "rows": format!("{r}:{r}") }))),
        (
            "own row in + value",
            vec![("home.insertRows", json!({ "rows": format!("{r}:{r}") })), ("cell.set", json!({ "cell": format!("A{r}"), "input": "ada" }))],
        ),
        ("own row out", one("home.deleteRows", json!({ "rows": format!("{r}:{r}") }))),
        ("paste", vec![("edit.copy", json!({ "range": format!("A{r}") })), ("edit.paste", json!({ "at": format!("G{r}") }))]),
        (
            "paste, then value",
            vec![
                ("edit.copy", json!({ "range": format!("A{r}") })),
                ("edit.paste", json!({ "at": format!("G{r}") })),
                ("cell.set", json!({ "cell": format!("E{r}"), "input": "777" })),
            ],
        ),
    ]
}

/// What Ben does, and the same done by anyone (his undo is somebody's delete).
fn ben_does() -> Vec<(&'static str, Steps)> {
    let one = |id: &'static str, p: serde_json::Value| vec![(id, p)];
    vec![
        ("types elsewhere", one("cell.set", json!({ "cell": "H6", "input": "ben" }))),
        ("row in above", one("home.insertRows", json!({ "rows": "2:2" }))),
        ("row out above", one("home.deleteRows", json!({ "rows": "2:2" }))),
        ("her row out", one("home.deleteRows", json!({ "rows": "3:3" }))),
        ("column in left", one("home.insertColumns", json!({ "cols": "A:A" }))),
        ("sorts", one("data.sortDescending", json!({ "range": "A1:G6" }))),
        ("shifts cells", one("home.insertCells", json!({ "range": "B2", "shift": "down" }))),
        ("sheet order", one("sheet.move", json!({ "sheet": 1, "to": 0 }))),
        ("her sheet out", one("home.deleteSheet", json!({ "sheet": 0 }))),
        ("pastes", vec![("edit.copy", json!({ "range": "A1" })), ("edit.paste", json!({ "at": "H6" }))]),
        ("undoes a row in", one("edit.undo", json!({}))),
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    /// Hers arrives after Ben's, and she hasn't heard of his.
    Slow,
    /// Entered while not connected.
    Offline,
    /// The server has it, but she never got the answer.
    AnswerLost,
}

/// One case: None when it is right, or not in and said; otherwise what went wrong.
fn case(line: Line, ada: &str, does: &Steps, ben: &str, his: &Steps) -> (String, bool) {
    let mut plain = start();
    let undo = ben == "undoes a row in";
    let (app, file) = serve(&plain);
    let mut b = Person::new(&app, &file, "ben");
    if undo {
        let before = vec![("home.insertRows", json!({ "rows": "2:2" }))];
        b.does(&before);
        b.settle(&app, &file);
        plain.execute("home.insertRows", json!({ "rows": "2:2" })).unwrap();
    }
    let mut a = Person::new(&app, &file, "ada");
    if line == Line::Offline {
        a.drops(&app, &file);
    }
    a.does(does);
    if line == Line::AnswerLost {
        for msg in std::mem::take(&mut a.held) {
            app.rooms.send(&app, &file, RoomMsg::From { client: a.conn.clone(), msg });
        }
        app.rooms.live_workbook(&file).unwrap();
        a.drops(&app, &file);
        b.settle(&app, &file);
    }
    b.does(his);
    b.settle(&app, &file);
    if line == Line::Slow {
        a.settle(&app, &file)
    } else {
        a.joins(&app, &file, "ada")
    }
    b.settle(&app, &file);
    a.settle(&app, &file);

    // As if hers had come first, and as if there were only his.
    let run = |s: &mut Session, steps: &Steps| {
        for (id, p) in steps {
            s.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
        }
    };
    let his = if undo { vec![("home.deleteRows", json!({ "rows": "2:2" }))] } else { his.clone() };
    let mut only_his = start();
    if undo {
        only_his.execute("home.insertRows", json!({ "rows": "2:2" })).unwrap();
    }
    run(&mut plain, does);
    run(&mut plain, &his);
    run(&mut only_his, &his);
    let (want, without) = (shows(&plain.active().unwrap().wb), shows(&only_his.active().unwrap().wb));
    let got = shows(&app.rooms.live_workbook(&file).unwrap());
    let mut wrong = false;
    let verdict = if got == want {
        "right".to_string()
    } else if got == without && !a.said.is_empty() {
        "not in, said".to_string()
    } else {
        wrong = true;
        let kind = if got == without { "NOT IN, NOT SAID" } else { "WRONG" };
        format!(
            "{kind}{}: {}",
            if a.said.is_empty() { "" } else { " (something said)" },
            differ(&want, &got).into_iter().take(5).collect::<Vec<_>>().join("; ")
        )
    };
    let screens = [&a, &b].iter().all(|p| shows(&p.s.active().unwrap().wb) == got);
    let screens = if screens { "" } else { " | SCREENS DIFFER" };
    (format!("T529|{ada}|{ben}|{verdict}{screens}"), wrong || !screens.is_empty())
}

fn table(line: Line) {
    let (mut all, mut wrong) = (Vec::new(), 0);
    for (ben, his) in ben_does() {
        for (ada, does) in ada_does(if ben == "undoes a row in" { 4 } else { 3 }) {
            let (row, bad) = case(line, ada, &does, ben, &his);
            wrong += usize::from(bad);
            all.push(row);
        }
    }
    assert_eq!(wrong, 0, "{wrong} of {} in a wrong place, unsaid:\n{}\n", all.len(), all.join("\n"));
}

#[test]
fn late_value_on_a_slow_line() {
    table(Line::Slow);
}

#[test]
fn late_value_entered_offline() {
    table(Line::Offline);
}

#[test]
fn late_value_whose_answer_was_lost() {
    table(Line::AnswerLost);
}

/// Undone offline, redone after Ben's row came in.
#[test]
fn late_value_undone_offline_and_redone_later() {
    let plain = start();
    let (app, file) = serve(&plain);
    let (mut a, mut b) = (Person::new(&app, &file, "ada"), Person::new(&app, &file, "ben"));
    a.drops(&app, &file);
    a.does(&vec![("cell.set", json!({ "cell": "B3", "input": "777" })), ("edit.undo", json!({}))]);
    b.does(&vec![("home.insertRows", json!({ "rows": "2:2" }))]);
    b.settle(&app, &file);
    a.joins(&app, &file, "ada");
    let row = |r: usize| shows(&app.rooms.live_workbook(&file).unwrap()).get(&format!("Sheet1!B{r:02}")).cloned();
    let back = (row(3), row(4));
    let redo = a.s.execute("edit.redo", json!({})).map(|_| ()).map_err(|e| e.to_string());
    let log = a.s.sync_log.replace(Vec::new()).unwrap();
    for st in a.q.merge_resizes(log, 0, false) {
        let heard = a.q.step(&mut a.s, st, true);
        a.hears(heard);
    }
    a.settle(&app, &file);
    let after = (row(3), row(4));
    let two = |x: &str, y: &str| (Some(x.to_string()), Some(y.to_string()));
    assert!(
        back == two("2", "3") && (after == two("2", "777") || !a.said.is_empty()),
        "T529 redo: back {back:?}, redo {redo:?}, after {after:?}, said {:?}",
        a.said
    );
}

//! Card 529: a value (formula, format, fill, row) entered while the server hasn't confirmed it, and
//! somebody else moves the cells meanwhile. It must land where it was meant, or not go in and be said.
//! Both people are the real queue (sync/src/queue.rs) and session, on a real room. The measure: the file
//! holds Ada's change in the row it was made for; anything else, unless she was told, is a wrong place.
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
    /// A tab from before card 529: it doesn't say when a change was made.
    old: bool,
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
            old: false,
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
            self.sends(app, file);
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

    /// What she sent arrives; she hears nothing yet.
    fn sends(&mut self, app: &Shared, file: &str) {
        for mut msg in std::mem::take(&mut self.held) {
            if let ToServer::Change { made, .. } = &mut msg
                && self.old
            {
                *made = None;
            }
            app.rooms.send(app, file, RoomMsg::From { client: self.conn.clone(), msg });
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
                // As every tab: what waited goes first, then where it is.
                self.held.push(ToServer::Presence { sheet: 0, sel: Default::default() });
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

/// Where r3's row is: its row, its cell in the number column, the first column, the row below it
/// (None: not below any more).
#[derive(Clone, Copy)]
struct Place {
    row: usize,
    number: usize,
    left: u8,
    below: Option<usize>,
    sheet: usize,
}

impl Place {
    fn row(row: usize) -> Place {
        Place { row, number: row, left: b'A', below: Some(row + 1), sheet: 0 }
    }
}

/// What Ada does to the row of r3 when it is at `p`. None: it can't be said any more.
fn ada_does(ada: &str, p: Place) -> Option<Steps> {
    let r = p.row;
    let col = |n: u8| char::from(p.left + n);
    let b = format!("{}{}", col(1), p.number);
    let rows = json!({ "rows": format!("{r}:{r}") });
    let e = |input: String| ("cell.set", json!({ "cell": format!("{}{r}", col(4)), "input": input }));
    let copy = ("edit.copy", json!({ "range": format!("{}{r}", col(0)) }));
    let paste = ("edit.paste", json!({ "at": format!("{}{r}", col(6)) }));
    Some(match ada {
        "value" => vec![("cell.set", json!({ "cell": b, "input": "777" }))],
        "value in an empty cell" => vec![e("777".into())],
        "formula" => vec![e(format!("={b}*100"))],
        "bold" => vec![("home.bold", json!({ "range": b, "on": true }))],
        "cleared" => vec![("edit.clearContents", json!({ "range": b }))],
        "fill down 2" => vec![("edit.fillDown", json!({ "range": format!("{b}:{}{}", col(1), p.below? + p.number - r) }))],
        "own row in" => vec![("home.insertRows", rows)],
        "own row in + value" => vec![("home.insertRows", rows), ("cell.set", json!({ "cell": format!("{}{r}", col(0)), "input": "ada" }))],
        "own row out" => vec![("home.deleteRows", rows)],
        "paste" => vec![copy, paste],
        "paste, then value" => vec![copy, paste, e("777".into())],
        _ => panic!("{ada}"),
    })
}

const ADA: &[&str] = &[
    "value",
    "value in an empty cell",
    "formula",
    "bold",
    "cleared",
    "fill down 2",
    "own row in",
    "own row in + value",
    "own row out",
    "paste",
    "paste, then value",
];

/// Where r3's row is after what Ben did (her row 3, or 4 when he undoes a row). None: gone.
fn moved(ben: &str) -> Option<Place> {
    let at = Place::row(3);
    Some(match ben {
        "types elsewhere" | "pastes" | "undoes a row in" => at,
        "row in above" => Place::row(4),
        "row out above" => Place::row(2),
        "column in left" => Place { left: b'B', ..at },
        "sorts" => Place { below: None, ..Place::row(4) },
        "shifts cells" => Place { number: 4, ..at },
        "sheet order" => Place { sheet: 1, ..at },
        "her row out" | "her sheet out" => return None,
        _ => panic!("{ben}"),
    })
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
        ("sorts", vec![("selection.set", json!({ "range": "A1" })), ("data.sortDescending", json!({ "range": "A1:G6" }))]),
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
fn case(line: Line, ada: &str, ben: &str, his: &Steps) -> (String, bool) {
    let mut plain = start();
    let undo = ben == "undoes a row in";
    let does = &ada_does(ada, Place::row(if undo { 4 } else { 3 })).unwrap();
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

    // His, then hers where the row of r3 is now; or hers first, when the server had it first.
    let run = |s: &mut Session, steps: &Steps| {
        for (id, p) in steps {
            s.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id} {p}: {e}"));
        }
    };
    let seen = |s: &Session| shows(&s.active().unwrap().wb);
    let his = if undo { vec![("home.deleteRows", json!({ "rows": "2:2" }))] } else { his.clone() };
    let mut only_his = start();
    if undo {
        run(&mut only_his, &vec![("home.insertRows", json!({ "rows": "2:2" }))]);
    }
    let mut want = Vec::new();
    if line == Line::AnswerLost {
        run(&mut plain, does);
        run(&mut plain, &his);
        want.push(seen(&plain));
        run(&mut only_his, &his);
    } else {
        run(&mut only_his, &his);
        let place = moved(ben);
        let hers = |ada: &str| {
            let place = place?;
            let mut both = start();
            if undo {
                run(&mut both, &vec![("home.insertRows", json!({ "rows": "2:2" }))]);
            }
            run(&mut both, &his);
            run(&mut both, &vec![("sheet.activate", json!({ "sheet": place.sheet }))]);
            run(&mut both, &ada_does(ada, place)?);
            Some(seen(&both))
        };
        want.extend(hers(ada));
        // The paste refused, what was typed after it in its place.
        if ada == "paste, then value" && !a.said.is_empty() {
            want.extend(hers("value in an empty cell"));
        }
    }
    let without = seen(&only_his);
    // She took out the row he took out too: nothing more to do, nothing to say.
    if ada == "own row out" && ben.starts_with("her ") {
        want.push(without.clone());
    }
    let got = shows(&app.rooms.live_workbook(&file).unwrap());
    let mut wrong = false;
    let verdict = if want.contains(&got) {
        "right".to_string()
    } else if got == without && !a.said.is_empty() {
        "not in, said".to_string()
    } else {
        wrong = true;
        let kind = if got == without { "NOT IN, NOT SAID" } else { "WRONG" };
        let told = if a.said.is_empty() { "" } else { " (something said)" };
        format!("{kind}{told}: {}", differ(want.last().unwrap_or(&without), &got).into_iter().take(5).collect::<Vec<_>>().join("; "))
    };
    let screens = [&a, &b].iter().all(|p| shows(&p.s.active().unwrap().wb) == got);
    let screens = if screens { "" } else { " | SCREENS DIFFER" };
    (format!("T529|{ada}|{ben}|{verdict}{screens}"), wrong || !screens.is_empty())
}

fn table(line: Line) {
    let (mut all, mut wrong) = (Vec::new(), 0);
    for (ben, his) in ben_does() {
        // His undo comes after her change then, and is refused.
        if line == Line::AnswerLost && ben == "undoes a row in" {
            continue;
        }
        for ada in ADA {
            let (row, bad) = case(line, ada, ben, &his);
            wrong += usize::from(bad);
            all.push(row);
        }
    }
    assert_eq!(wrong, 0, "{wrong} of {} in a wrong place, unsaid: {}", all.len(), all.join(" ## "));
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

fn set(cell: &str, input: &str) -> (&'static str, serde_json::Value) {
    ("cell.set", json!({ "cell": cell, "input": input }))
}

fn row_in() -> Steps {
    vec![("home.insertRows", json!({ "rows": "2:2" }))]
}

/// The two of them on the rows of `start`.
fn both() -> (Shared, String, Person, Person) {
    let (app, file) = serve(&start());
    let (a, b) = (Person::new(&app, &file, "ada"), Person::new(&app, &file, "ben"));
    (app, file, a, b)
}

/// On the first sheet of the file.
fn holds(app: &Shared, file: &str, at: &str) -> String {
    let at = gridcraft_engine::core::CellRef::parse(at).unwrap();
    app.rooms.live_workbook(file).unwrap().sheets[0].value(at).to_text().unwrap()
}

/// Her own undo takes out her row: what she typed before she saw that is meant for a row further up.
/// An undo of a value moves nothing.
#[test]
fn late_value_after_her_own_undo() {
    for (first, lands) in [(row_in(), false), (vec![set("H1", "x")], true)] {
        let (app, file, mut a, _b) = both();
        a.does(&first);
        a.settle(&app, &file);
        a.does(&vec![("edit.undo", json!({})), set("B4", "777")]);
        a.settle(&app, &file);
        assert_eq!(holds(&app, &file, "B4"), if lands { "777" } else { "4" }, "{first:?}");
        assert_eq!(a.said.is_empty(), lands, "{:?}", a.said);
        assert!(lands || a.said.concat().contains("Not put in: B4 on Sheet1 (\u{201c}777\u{201d})"), "{:?}", a.said);
    }
}

/// She undoes the value before she hears that it was refused: nothing older of hers is undone.
#[test]
fn late_value_undone_before_the_refusal() {
    let (app, file, mut a, mut b) = both();
    a.does(&vec![set("H1", "older")]);
    a.settle(&app, &file);
    b.settle(&app, &file);
    b.does(&row_in());
    b.settle(&app, &file);
    a.does(&vec![set("B3", "777"), ("edit.undo", json!({}))]);
    a.settle(&app, &file);
    assert_eq!((holds(&app, &file, "H1"), holds(&app, &file, "B3")), ("older".into(), "2".into()));
    assert_eq!(a.said.len(), 1, "{:?}", a.said);
}

/// A fill made on a refused value doesn't go in either.
#[test]
fn late_value_takes_a_fill_along() {
    let (app, file, mut a, mut b) = both();
    b.does(&row_in());
    b.settle(&app, &file);
    a.does(&vec![set("B3", "777")]);
    a.sends(&app, &file);
    // She hears of his row, but not yet of the refusal.
    loop {
        let m = serde_json::from_str(&a.rx.try_recv().unwrap()).unwrap();
        let his = matches!(m, ToClient::Applied { .. });
        a.message(m);
        if his {
            break;
        }
    }
    a.does(&vec![("edit.fillDown", json!({ "range": "B3:B5" }))]);
    a.settle(&app, &file);
    let all = shows(&app.rooms.live_workbook(&file).unwrap());
    assert!(!all.values().any(|v| v == "777"), "{all:?}");
    assert_eq!(shows(&a.s.active().unwrap().wb), all);
}

/// What moves no cell refuses nothing, undone or not, and says nothing.
#[test]
fn late_value_lands_after_harmless_changes() {
    let (app, file, mut a, mut b) = both();
    b.does(&vec![set("H6", "ben"), ("edit.undo", json!({}))]);
    b.does(&vec![("home.alignCenter", json!({ "range": "B3" })), ("view.freezePanes", json!({ "cell": "A2" }))]);
    b.does(&vec![("data.filter", json!({ "range": "A1:C6" })), set("H1", "=IMPORTRANGE(\"nosuchfile\",\"A1:A1\")")]);
    b.settle(&app, &file);
    let results = vec![("nosuchfile".to_string(), "A1:A1".to_string(), Ok(json!([["fresh"]])))];
    app.rooms.send(&app, &file, RoomMsg::Imports { results, asked: u64::MAX, chain: Vec::new() });
    assert_eq!(holds(&app, &file, "H1"), "fresh");
    a.does(&vec![set("B3", "777")]);
    a.settle(&app, &file);
    assert_eq!((holds(&app, &file, "B3").as_str(), &a.said), ("777", &vec![]));
}

/// Ben cuts her row out and puts it further down: her value is not for the empty row that stays, nor
/// after he undid that.
#[test]
fn late_value_after_ben_cut_her_row() {
    for undone in [false, true] {
        let (app, file, mut a, mut b) = both();
        let cut = vec![("edit.cut", json!({ "range": "A3:C3" })), ("edit.paste", json!({ "at": "A9" }))];
        b.does(&cut);
        b.settle(&app, &file);
        assert_eq!((holds(&app, &file, "B3"), holds(&app, &file, "B9")), (String::new(), "3".into()), "the row moved");
        if undone {
            a.settle(&app, &file);
            b.does(&vec![("edit.undo", json!({}))]);
            b.settle(&app, &file);
        }
        a.does(&vec![set(if undone { "B9" } else { "B3" }, "777")]);
        a.settle(&app, &file);
        let all = shows(&app.rooms.live_workbook(&file).unwrap());
        assert!(!all.values().any(|v| v == "777"), "undone {undone}: {all:?}");
        assert!(a.said.concat().contains("(\u{201c}777\u{201d})"), "{:?}", a.said);
        assert_eq!(shows(&a.s.active().unwrap().wb), all);
    }
}

/// A filter hides r3 and r4. Delete and a fill leave out what a filter hides, so when Ben takes the
/// filter off (or it comes on) before hers arrives they would reach rows she did not see. A value
/// typed into one cell goes in.
#[test]
fn late_value_when_the_filter_changed() {
    let only_r2_r5 = || ("data.filterBy", json!({ "column": 0, "values": ["r2", "r5"] }));
    let clear = || ("edit.clearContents", json!({ "range": "B2:B5" }));
    let fill = || ("edit.fillDown", json!({ "range": "B2:B5" }));
    for (hers, on_before, lands) in
        [(clear(), true, false), (fill(), true, false), (clear(), false, false), (set("B5", "777"), true, true), (set("B5", "777"), false, true)]
    {
        let (app, file, mut a, mut b) = both();
        b.does(&vec![("data.filter", json!({ "range": "A1:C6" }))]);
        if on_before {
            b.does(&vec![only_r2_r5()]);
        }
        b.settle(&app, &file);
        a.settle(&app, &file);
        b.does(&vec![if on_before { ("data.clearFilter", json!({})) } else { only_r2_r5() }]);
        b.settle(&app, &file);
        let id = hers.0;
        a.does(&vec![hers]);
        a.settle(&app, &file);
        let column = ["B2", "B3", "B4", "B5"].map(|c| holds(&app, &file, c));
        assert_eq!(column, ["2", "3", "4", if lands { "777" } else { "5" }], "{id}, filtered before: {on_before}");
        assert_eq!(a.said.is_empty(), lands, "{id}: {:?}", a.said);
    }
}

/// More moves than the room keeps: what was made before the forgotten ones is refused and named, what
/// was made after them is not.
#[test]
fn late_value_after_more_moves_than_are_kept() {
    let (app, file, mut a, mut b) = both();
    let mut c = Person::new(&app, &file, "cy");
    let far = || vec![("home.insertRows", json!({ "rows": "40:40" }))];
    b.does(&far());
    b.settle(&app, &file);
    c.settle(&app, &file);
    for _ in 0..MOST_MOVERS {
        c.does(&far());
        c.settle(&app, &file);
    }
    a.does(&vec![set("B3", "777")]);
    a.settle(&app, &file);
    assert_eq!(holds(&app, &file, "B3"), "3");
    assert!(a.said.concat().contains("Not put in: B3 on Sheet1 (\u{201c}777\u{201d})"), "{:?}", a.said);
    c.does(&vec![set("B4", "cy")]);
    c.settle(&app, &file);
    assert_eq!((holds(&app, &file, "B4").as_str(), &c.said), ("cy", &vec![]), "she had them all");
}

/// Far more changes than the room remembers one by one: it still knows whether one moved cells.
#[test]
fn late_value_after_a_thousand_changes() {
    for moves in [false, true] {
        let (app, file, mut a, mut b) = both();
        if moves {
            b.does(&row_in());
        }
        for n in 0..1100 {
            b.does(&vec![set("H6", &n.to_string())]);
        }
        b.settle(&app, &file);
        a.does(&vec![set("B3", "777")]);
        a.settle(&app, &file);
        assert_eq!(holds(&app, &file, "B3"), if moves { "2" } else { "777" });
        assert_eq!(a.said.is_empty(), !moves, "{:?}", a.said);
    }
}

/// Typed before the first Welcome, on a copy the room can't place: not in, and said.
#[test]
fn late_value_typed_before_joining() {
    let (app, file, _a, mut b) = both();
    b.does(&row_in());
    b.settle(&app, &file);
    let mut c = Person::new(&app, &file, "cy");
    c.q = Queue::default();
    leave(&app, &file, &c.conn);
    c.online = false;
    c.does(&vec![set("B3", "777")]);
    c.joins(&app, &file, "cyd");
    assert_eq!(holds(&app, &file, "B3"), "2");
    assert!(c.said.concat().contains("Not put in: B3 on Sheet1 (\u{201c}777\u{201d})"), "{:?}", c.said);
}

/// Thirty values typed offline over others and in empty cells: every one is in or named.
#[test]
fn late_value_thirty_of_them() {
    let (app, file, mut a, mut b) = both();
    a.drops(&app, &file);
    let cells: Vec<String> = (0..30).map(|n| format!("{}{}", char::from(b'A' + n % 5), n / 5 + 1)).collect();
    for c in &cells {
        a.does(&vec![set(c, &format!("new {c}"))]);
    }
    b.does(&row_in());
    b.settle(&app, &file);
    a.joins(&app, &file, "ada");
    let said = a.said.concat();
    for c in &cells {
        assert_eq!(said.matches(&format!("Not put in: {c} on Sheet1 (\u{201c}new {c}\u{201d})")).count(), 1, "{c}: {said}");
    }
    assert!(!shows(&app.rooms.live_workbook(&file).unwrap()).values().any(|v| v.starts_with("new")));
}

/// A tab from before card 529 raises the revision of what waits in it. What it sends again after a
/// lost connection is judged by what it surely had; what it does after that by what it says.
#[test]
fn late_value_from_an_older_tab() {
    for (moves, known) in [(true, true), (false, true), (true, false)] {
        let (app, file, mut a, mut b) = both();
        a.old = true;
        if known {
            a.does(&vec![set("H1", "x")]);
            a.settle(&app, &file);
        }
        a.drops(&app, &file);
        a.does(&vec![set("B3", "777")]);
        b.does(&if moves { row_in() } else { vec![set("H6", "ben")] });
        b.settle(&app, &file);
        a.joins(&app, &file, "ada");
        a.settle(&app, &file);
        assert_eq!(holds(&app, &file, "B3"), if moves { "2" } else { "777" }, "known: {known}");
        assert_eq!(a.said.is_empty(), !moves, "{:?}", a.said);
        // It goes on working, also after somebody moved cells again and it heard.
        b.does(&row_in());
        b.settle(&app, &file);
        a.settle(&app, &file);
        let said = a.said.len();
        a.does(&vec![set("B3", "after")]);
        a.settle(&app, &file);
        assert_eq!((holds(&app, &file, "B3").as_str(), a.said.len()), ("after", said));
        // On a slow line it says itself that it had not heard.
        b.does(&row_in());
        b.settle(&app, &file);
        a.does(&vec![set("B4", "late")]);
        a.settle(&app, &file);
        assert!(holds(&app, &file, "B4") != "late" && a.said.len() > said, "{:?}", a.said);
    }
}

/// An older tab that never changed anything here comes back and types: nothing to refuse.
#[test]
fn late_value_an_older_tab_that_only_looked() {
    let (app, file, mut a, mut b) = both();
    a.old = true;
    a.drops(&app, &file);
    b.does(&row_in());
    b.settle(&app, &file);
    a.joins(&app, &file, "ada");
    a.does(&vec![set("B3", "777")]);
    a.settle(&app, &file);
    assert_eq!((holds(&app, &file, "B3").as_str(), &a.said), ("777", &vec![]));
}

/// The server asked an older tab for a finished state, and somebody's row came in before it got that:
/// what waited behind it comes with a raised revision too.
#[test]
fn late_value_behind_a_finished_state_from_an_older_tab() {
    let (app, file, mut a, mut b) = both();
    a.old = true;
    a.does(&vec![("home.bold", json!({ "range": "A1", "on": true })), set("E3", "777")]);
    if let Some(ToServer::Change { change: Change::Cmd { fp, .. }, .. }) = a.held.first_mut() {
        *fp = "another result".into();
    }
    a.sends(&app, &file);
    b.does(&row_in());
    b.settle(&app, &file);
    a.settle(&app, &file);
    let all = shows(&app.rooms.live_workbook(&file).unwrap());
    assert!(!all.values().any(|v| v == "777") && a.said.concat().contains("E3"), "{:?} {all:?}", a.said);
    // Heard: it goes on.
    a.does(&vec![set("E4", "778")]);
    a.settle(&app, &file);
    assert_eq!(holds(&app, &file, "E4"), "778");
}

/// A revision nobody can have: refused, whatever happened since.
#[test]
fn late_value_made_on_a_revision_that_is_none() {
    for odd in [0, u64::MAX] {
        let (app, file, mut a, _b) = both();
        a.does(&vec![set("B3", "777")]);
        if let Some(ToServer::Change { made, .. }) = a.held.iter_mut().find(|m| matches!(m, ToServer::Change { .. })) {
            *made = Some(odd);
        }
        a.settle(&app, &file);
        assert_eq!((holds(&app, &file, "B3").as_str(), a.said.len()), ("3", 1), "{odd}");
    }
}

/// The room closed and opened again in between: the same contents are the same place; a row put in is not.
#[test]
fn late_value_over_a_restart() {
    for moves in [false, true] {
        let (app, file, mut a, mut b) = both();
        a.settle(&app, &file);
        a.drops(&app, &file);
        a.does(&vec![set("B3", "777")]);
        if moves {
            b.does(&row_in());
            b.settle(&app, &file);
        }
        app.rooms.stop(&app, Duration::from_secs(30));
        let store = Store { root: app.store.root.clone(), keep: 3, spaces: false };
        let app = Arc::new(App::for_test(store).base(app.store.root.clone()).location(String::new()).auth(false).build());
        a.joins(&app, &file, "ada");
        assert_eq!(holds(&app, &file, "B3"), if moves { "2" } else { "777" });
        assert_eq!(a.said.is_empty(), !moves, "{:?}", a.said);
    }
}

/// MEASURE, not kept: a long time offline, then a row by Ben.
#[test]
fn late_value_measure() {
    for n in [50usize, 100, 200] {
        let (app, file, mut a, mut b) = both();
        a.drops(&app, &file);
        for k in 0..n {
            a.does(&vec![set(&format!("K{}", k + 10), &format!("v{k}"))]);
        }
        b.does(&row_in());
        b.settle(&app, &file);
        let t = Instant::now();
        a.joins(&app, &file, "ada");
        eprintln!("MEASURE {n} values refused in {:?}", t.elapsed());
    }
}

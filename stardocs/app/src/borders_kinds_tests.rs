//! Every kind of paragraph a file can hold, in pairs, under every single change of the Borders and
//! shading window: what nobody chose stays, on the page, as Word reads it and in the saved file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "test code")]
use crate::borders::{self, APPLY, Paint, Patch};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Arc;
use wordcraft_doc::para::Paragraph;
use wordcraft_doc::props::{Border, BorderStyle, Borders, Highlight, Rgb};
use wordcraft_doc::{Document, Path, StoryRef};
use wordcraft_engine::{Session, io};
const BODY: StoryRef = StoryRef::Body;
const RED: Rgb = Rgb(255, 0, 0);
type S4 = [Option<Border>; 4];
fn s4(b: Option<Borders>) -> S4 {
    let b = b.unwrap_or_default();
    [b.top, b.bottom, b.left, b.right]
}
fn vis(b: S4) -> S4 {
    b.map(|x| x.filter(Border::is_visible))
}
fn ln(style: BorderStyle, width: f32, space: f32, c: Option<Rgb>) -> Option<Border> {
    Some(Border { style, width, space, color: c })
}
/// The kinds of paragraph a file can hold.
fn make(kind: usize, p: &mut Paragraph) {
    let a = ln(BorderStyle::ThinThickSmallGap, 3.0, 9.0, Some(Rgb(1, 2, 3)));
    let b = ln(BorderStyle::Dashed, 0.75, 2.0, None);
    let nil = ln(BorderStyle::None, 0.0, 0.0, None);
    let n = p.len();
    match kind {
        1 => p.props.borders = Some(Borders { top: a, bottom: b, left: b, right: a, between: None, inside_v: None }),
        2 => p.props.borders = Some(Borders { left: b, between: a, ..Borders::default() }),
        3 => p.props.style = Some("Quote".into()),
        4 => {
            p.props.style = Some("Quote".into());
            p.props.borders = Some(Borders { top: nil, bottom: a, left: b, right: nil, between: None, inside_v: None });
        }
        5 => p.format(0, n, &|c| c.border = b).unwrap(),
        6 => {
            p.props.borders = Some(Borders::box_(a.unwrap()));
            p.format(0, n, &|c| c.border = b).unwrap();
        }
        7 => p.format(1, 3, &|c| (c.border, c.highlight, c.shading) = (a, Some(Highlight::Yellow), Some(RED))).unwrap(),
        8 => {
            p.props.shading = Some(Rgb(9, 9, 9));
            p.format(0, n, &|c| c.highlight = Some(Highlight::Yellow)).unwrap();
        }
        9 => p.props.borders = Some(Borders::box_(nil.unwrap())),
        _ => {}
    }
}
const KINDS: usize = 10;
fn doc(ks: &[usize], between_in_style: bool) -> Session {
    let mut s = Session::new(Document::from_text(&["Outside", "Alpha", "Bravo", "Outside"][..].join("\n")));
    borders::install(&mut s);
    let q = Arc::make_mut(&mut s.doc.styles).get_mut("Quote").unwrap();
    q.para.borders = Some(Borders {
        between: if between_in_style { ln(BorderStyle::Single, 1.0, 1.0, None) } else { None },
        ..Borders::box_(Border::single(1.5))
    });
    for (i, k) in ks.iter().enumerate() {
        make(*k, s.doc.para_mut(BODY, &Path::top(i + 1)).unwrap());
    }
    s
}
fn all(d: &Document) -> Vec<Paragraph> {
    d.para_paths(BODY).iter().map(|p| d.para(BODY, p).unwrap().clone()).collect()
}
fn chars<T: PartialEq + Clone>(p: &Paragraph, f: impl Fn(&wordcraft_doc::CharProps) -> T) -> Vec<T> {
    (0..p.len()).map(|i| f(p.run_ranges().find(|(r, _)| r.contains(&i)).unwrap().1)).collect()
}
/// As the format says Word resolves it: a side the paragraph leaves out comes from its style.
fn word(d: &Document, p: &Paragraph) -> (S4, Option<Border>) {
    let st = d.styles.resolve_para(&wordcraft_doc::props::ParaProps { borders: None, ..p.props.clone() }).borders;
    let (o, t) = (s4(p.props.borders), s4(st));
    let v = |x: Option<Border>| x.filter(Border::is_visible);
    (std::array::from_fn(|i| v(o[i].or(t[i]))), v(p.props.borders.and_then(|b| b.between).or(st.and_then(|b| b.between))))
}

#[test]
fn what_nobody_chose_stays() {
    let mut pats: Vec<(String, Patch)> = Vec::new();
    let d = Patch::default();
    pats.push(("colour".into(), Patch { color: Some(Paint::Is(RED)), ..d.clone() }));
    pats.push(("line".into(), Patch { line: Some(BorderStyle::Dotted), ..d.clone() }));
    pats.push(("width".into(), Patch { width: Some(6.0), ..d.clone() }));
    for i in 0..4 {
        for on in [true, false] {
            let mut sides = [None; 4];
            sides[i] = Some(on);
            pats.push((format!("side{on}"), Patch { sides, ..d.clone() }));
        }
    }
    pats.push(("bg".into(), Patch { background: Some(Paint::Is(RED)), ..d.clone() }));
    pats.push(("bgnone".into(), Patch { background: Some(Paint::None), ..d.clone() }));
    pats.push(("box".into(), Patch { all: Some(true), ..d.clone() }));
    pats.push(("none".into(), Patch { all: Some(false), ..d.clone() }));
    let mut bad: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut runs = 0;
    for bs in [false, true] {
        for k in 0..KINDS * KINDS {
            let ks = [k / KINDS, k % KINDS];
            for multi in [true, false] {
                for (name, pat) in &pats {
                    runs += 1;
                    let mut s = doc(&ks, bs);
                    let (a, b) = if multi { ((1, 0), (2, 5)) } else { ((1, 0), (1, 5)) };
                    s.run("select.range", &json!({"anchor": {"block": a.0, "off": a.1}, "focus": {"block": b.0, "off": b.1}})).unwrap();
                    let before = s.doc.clone();
                    let kind = if multi { "paras" } else { "one" };
                    s.run(APPLY, &json!({"target": kind, "patch": pat})).unwrap();
                    let after = s.doc.clone();
                    let mut note = |what: &str, i: usize| {
                        let e = bad.entry(format!("{what} | {name}")).or_insert((0, format!("kinds {ks:?} multi {multi} para {i}")));
                        e.0 += 1;
                    };
                    let (x, y) = (all(&before), all(&after));
                    let last = if multi { 2 } else { 1 };
                    for i in 0..4 {
                        let (p, q) = (&x[i], &y[i]);
                        if i == 0 || i > last {
                            // A box shared with the neighbour may be the first choice; "one"/"paras" was asked for.
                            if p != q {
                                note("OTHER PARAGRAPH", i);
                            }
                            continue;
                        }
                        if p.text != q.text || p.objects != q.objects {
                            note("TEXT", i);
                        }
                        let rest = |p: &Paragraph| {
                            let mut z = p.props.clone();
                            z.borders = None;
                            z.shading = None;
                            z
                        };
                        if rest(p) != rest(q) {
                            note("OTHER PROPS", i);
                        }
                        let (cb0, cb1) = (chars(p, |c| c.border), chars(q, |c| c.border));
                        let (cf0, cf1) = (chars(p, |c| (c.highlight, c.shading)), chars(q, |c| (c.highlight, c.shading)));
                        let own_other = |c: &wordcraft_doc::CharProps| {
                            let mut c = c.clone();
                            (c.border, c.highlight, c.shading) = (None, None, None);
                            c
                        };
                        if chars(p, own_other) != chars(q, own_other) {
                            note("OTHER CHAR PROPS", i);
                        }
                        let bg = name.starts_with("bg");
                        if bg && (p.props.borders != q.props.borders || cb0 != cb1) {
                            note("BG CHANGED A BORDER", i);
                        }
                        if !bg && (p.props.shading != q.props.shading || cf0 != cf1) {
                            note("BORDER CHANGED A BACKGROUND", i);
                        }
                        if bg {
                            continue;
                        }
                        let (r0, r1) = (before.styles.resolve_para(&p.props).borders, after.styles.resolve_para(&q.props).borders);
                        let (v0, v1) = (vis(s4(r0)), vis(s4(r1)));
                        let bt = |b: Option<Borders>| b.and_then(|b| b.between).filter(Border::is_visible);
                        let (w0, w1) = (word(&before, p), word(&after, q));
                        let words_only = v0 == [None; 4] && !cb0.is_empty() && cb0.iter().all(Option::is_some);
                        match name.as_str() {
                            "colour" | "line" | "width" => {
                                let same = |a: S4, b: S4| {
                                    (0..4).all(|j| match (a[j], b[j]) {
                                        (None, None) => true,
                                        (Some(a), Some(b)) => {
                                            a.space == b.space
                                                && (name == "colour" || a.color == b.color)
                                                && (name == "line" || a.style == b.style)
                                                && (name == "width" || a.width == b.width)
                                        }
                                        _ => false,
                                    })
                                };
                                if !same(v0, v1) {
                                    note("SIDES page", i);
                                }
                                if !same(w0.0, w1.0) {
                                    note("SIDES word", i);
                                }
                                if bt(r0) != bt(r1) || w0.1 != w1.1 {
                                    note("BETWEEN", i);
                                }
                                if !words_only && cb0 != cb1 {
                                    note("WORDS BOX", i);
                                }
                            }
                            n if n.starts_with("side") => {
                                let j = pat.sides.iter().position(Option::is_some).unwrap();
                                if (0..4).any(|z| z != j && v0[z] != v1[z]) {
                                    note("OTHER SIDES page", i);
                                }
                                if (0..4).any(|z| z != j && w0.0[z] != w1.0[z]) {
                                    note("OTHER SIDES word", i);
                                }
                                if cb0 != cb1 {
                                    note("WORDS BOX", i);
                                }
                                if v1[j].is_some() != pat.sides[j].unwrap() || w1.0[j].is_some() != pat.sides[j].unwrap() {
                                    note("SIDE NOT AS CHOSEN", i);
                                }
                                if bt(r0) != bt(r1) || w0.1 != w1.1 {
                                    note("BETWEEN", i);
                                }
                            }
                            "box" => {
                                if v1.iter().any(Option::is_none) || w1.0.iter().any(Option::is_none) {
                                    note("NO BOX", i);
                                }
                                if bt(r1) != w1.1 {
                                    note("BETWEEN IN WORD ONLY", i);
                                }
                                if cb1.iter().all(Option::is_some) && !cb1.is_empty() {
                                    note("BOX LEFT", i);
                                }
                                if multi && i == 1 && !borders::joined(&after.styles, &y[1], &y[2]) {
                                    note("NOT ONE BOX", i);
                                }
                                if multi && i == 1 && w1 != word(&after, &y[2]) {
                                    note("NOT ONE BOX in word", i);
                                }
                            }
                            _ => {
                                if v1 != [None; 4] || w1.0 != [None; 4] || w1.1.is_some() || bt(r1).is_some() {
                                    note("NONE LEFT SOMETHING", i);
                                }
                            }
                        }
                    }
                    if !after.same_content(&before) {
                        assert!(s.undo());
                        if !s.doc.same_content(&before) {
                            note("UNDO", 9);
                        }
                        let _ = s.run("edit.redo", &json!({}));
                        if !s.doc.same_content(&after) {
                            note("REDO", 9);
                        }
                    }
                    // Through the file: the paragraphs outside, against the file saved unchanged.
                    if k % 7 == 0 {
                        let f = |d: &Document| all(&io::open_bytes("a.docx", &io::save_bytes("a.docx", d).unwrap()).unwrap());
                        let (m, n) = (f(&before), f(&after));
                        for i in [0, 3] {
                            if m[i] != n[i] {
                                note("FILE: OTHER PARAGRAPH", i);
                            }
                        }
                        for i in 1..=last {
                            if n[i].props.borders != y[i].props.borders {
                                note("FILE: BORDERS NOT KEPT", i);
                            }
                        }
                    }
                }
            }
        }
    }
    let t: String = bad.iter().map(|(k, (n, e))| format!("{k}: {n} x, first {e}\n")).collect();
    assert!(bad.is_empty(), "{runs} runs\n{t}");
}

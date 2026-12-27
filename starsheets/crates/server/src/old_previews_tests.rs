//! Card 638, last part: a document that only has a light preview gets a dark one from the server, made
//! from the light one, if nothing in the file is a picture. Through the real router.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::collections::BTreeMap;

use serde_json::json;

use crate::Shared;
use crate::docx_comments::tests::{NS, zip_of};
use crate::tests::{Got, app, cookie_of, owned, post, send};
use crate::thumbs;

type Px = [u8; 3];

/// Each colour of the test's light preview, and what the server must make of it: Docs' own rule for a
/// dark page (lightness turned, hue kept, black lifted to the paper 51,51,51).
const COLOURS: [(Px, Px); 5] =
    [([255; 3], [51; 3]), ([0; 3], [255; 3]), ([128; 3], [152; 3]), ([31, 56, 100], [175, 195, 230]), ([255, 0, 0], [255, 51, 51])];

/// A preview as Docs sends one, with the colours above in columns; `h` tells two of them apart.
fn light(h: u32) -> Vec<u8> {
    let column = |x: u32| COLOURS[(x * COLOURS.len() as u32 / thumbs::WIDTH) as usize].0;
    let img = image::RgbImage::from_fn(thumbs::WIDTH, h, |x, _| image::Rgb(column(x)));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn pixels(png: &[u8]) -> image::RgbImage {
    image::load_from_memory(png).unwrap().to_rgb8()
}

/// Whether `png` is the dark form of `light(h)`, every pixel of it.
fn is_dark_of(png: &[u8], h: u32) -> bool {
    let (from, to) = (pixels(&light(h)), pixels(png));
    let turned = |p: Px| COLOURS.iter().find(|(l, _)| *l == p).unwrap().1;
    from.dimensions() == to.dimensions() && from.pixels().zip(to.pixels()).all(|(l, d)| turned(l.0) == d.0)
}

const TEXT: &str = r#"<w:p><w:r><w:rPr><w:color w:val="1F3864"/></w:rPr><w:t>A heading</w:t></w:r></w:p>"#;
const DRAWING: &str = r#"<w:p><w:r><w:drawing><wp:inline/></w:drawing></w:r></w:p>"#;

fn part(root: &str, body: &str) -> Vec<u8> {
    format!(r#"<?xml version="1.0" encoding="UTF-8"?><w:{root} {NS}>{body}</w:{root}>"#).into_bytes()
}

/// A Word file with this document part and these parts besides.
fn docx(document: Vec<u8>, more: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut all = vec![
        ("[Content_Types].xml", b"<Types/>".to_vec()),
        ("_rels/.rels", b"<Relationships/>".to_vec()),
        ("word/document.xml", document),
        ("word/styles.xml", part("styles", "")),
        ("word/settings.xml", part("settings", "<w:displayBackgroundShape/>")),
        ("word/theme/theme1.xml", b"<a:theme/>".to_vec()),
        ("word/fonts/font1.odttf", vec![1, 2, 3]),
        ("docProps/core.xml", b"<cp:coreProperties/>".to_vec()),
        ("docProps/thumbnail.jpeg", vec![1, 2, 3]),
    ];
    all.extend(more.iter().cloned());
    zip_of(&all)
}

/// A part or a list in a zip by hand: `sig`, then these numbers of two bytes.
fn record(sig: &[u8; 4], numbers: &[u16]) -> Vec<u8> {
    sig.iter().copied().chain(numbers.iter().flat_map(|n| n.to_le_bytes())).collect()
}

fn low_high(n: usize) -> [u16; 2] {
    [(n & 0xFFFF) as u16, (n >> 16) as u16]
}

/// A Word file whose `parts` parts are all the same `size` packed bytes, which unpack to nothing.
fn shared(parts: usize, size: usize) -> Vec<u8> {
    let mut data = [0, 0, 0, 0xFF, 0xFF].repeat(size / 5);
    data.extend([1, 0, 0, 0xFF, 0xFF]);
    let [l, h] = low_high(data.len());
    let name = "word/document.xml";
    let mut out = record(b"PK\x03\x04", &[20, 0, 8, 0, 0x21, 0, 0, l, h, 0, 0, name.len() as u16, 0]);
    out.extend(name.bytes());
    out.extend(data);
    let (start, mut list) = (out.len(), vec![]);
    for i in 0..parts {
        let name = if i == 0 { name.to_string() } else { format!("word/part{i}.xml") };
        list.extend(record(b"PK\x01\x02", &[20, 20, 0, 8, 0, 0x21, 0, 0, l, h, 0, 0, name.len() as u16, 0, 0, 0, 0, 0, 0, 0, 0]));
        list.extend(name.bytes());
    }
    out.extend(&list);
    out.extend(end_of_list(parts, list.len(), start));
    out
}

fn end_of_list(parts: usize, size: usize, start: usize) -> Vec<u8> {
    let ([a, b], [c, d]) = (low_high(size), low_high(start));
    record(b"PK\x05\x06", &[0, 0, parts as u16, parts as u16, a, b, c, d, 0])
}

/// `file` with `n` wrong ends after its own, each of which sends a reader through the whole list again.
fn wrong_ends(mut file: Vec<u8>, n: usize) -> Vec<u8> {
    let at = file.len() - 22;
    let number = |i: usize, len: usize| file[at + i..at + i + len].iter().rev().fold(0, |n, b| n << 8 | usize::from(*b));
    let wrong = end_of_list(number(10, 2) + 1, number(12, 4), number(16, 4));
    file.extend(wrong.repeat(n));
    file
}

fn plain() -> Vec<u8> {
    docx(part("document", &format!("<w:body>{TEXT}</w:body>")), &[])
}

fn body(xml: &str) -> Vec<u8> {
    docx(part("document", &format!("<w:body>{TEXT}{xml}</w:body>")), &[])
}

/// A server without accounts with one file in it.
struct One {
    app: Shared,
    name: String,
    id: String,
}

impl One {
    fn new(name: &str, bytes: &[u8]) -> One {
        let app = app(false);
        std::fs::write(app.store.root.join(name), bytes).unwrap();
        let id = app.store.synced_index().unwrap().keys().next().unwrap().clone();
        One { app, name: name.into(), id }
    }
    fn version(&self) -> String {
        self.app.store.version_of(&self.app.store.full(&self.name)).unwrap()
    }
    async fn get(&self, query: &str, tag: &str) -> Got {
        let extra = [("if-none-match", tag)];
        let extra = if tag.is_empty() { &[][..] } else { &extra[..] };
        send(&self.app, "10.8.6.1", "GET", &format!("/api/files/{}/thumb?{query}", self.id), "", extra, vec![]).await
    }
    async fn put(&self, query: &str, png: Vec<u8>) {
        let url = format!("/api/files/{}/thumb?version={}{query}", self.id, self.version());
        assert_eq!(send(&self.app, "10.8.6.1", "PUT", &url, "", &[], png).await.status, 200);
    }
    /// Every file under the server's folder with its bytes and time: the document and the kept previews.
    fn disk(&self) -> BTreeMap<std::path::PathBuf, (Vec<u8>, std::time::SystemTime)> {
        let (mut out, mut dirs) = (BTreeMap::new(), vec![self.app.store.root.clone()]);
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let m = e.metadata().unwrap();
                if m.is_dir() {
                    dirs.push(e.path());
                } else {
                    out.insert(e.path(), (std::fs::read(e.path()).unwrap(), m.modified().unwrap()));
                }
            }
        }
        out
    }
}

impl Drop for One {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.app.store.root);
    }
}

fn tag(g: &Got) -> String {
    g.headers["etag"].to_str().unwrap().to_string()
}

#[tokio::test]
async fn a_document_with_only_a_light_preview_gets_a_dark_one() {
    let one = One::new("Letter.docx", &plain());
    one.put("", light(40)).await;
    let v = one.version();
    let before = one.disk();
    let dark = one.get("dark=1", "").await;
    assert_eq!(dark.status, 200);
    assert!(is_dark_of(&dark.bytes, 40), "each colour turned as Docs turns it");
    let exact = one.get(&format!("exact=1&version={v}&dark=1"), "").await;
    assert_eq!((exact.status, &exact.bytes), (200, &dark.bytes), "Drive's pair for a colour of one's own");
    // The light one is what it was, for light mode and for the pair.
    for q in [String::new(), "dark=0".into(), format!("exact=1&version={v}")] {
        assert_eq!(one.get(&q, "").await.bytes, light(40), "{q}");
    }
    assert_eq!(one.get("exact=1&version=0-0&dark=1", "").await.status, 404, "a version the file doesn't have");
    assert!(before == one.disk(), "nothing written: same file, same date, same previews");
    assert_eq!(one.version(), v);
}

/// Docs asks with the tag of the real dark preview whether that one is there.
#[tokio::test]
async fn the_made_one_never_passes_for_the_real_one() {
    let one = One::new("Letter.docx", &plain());
    one.put("", light(40)).await;
    let real = starbase_design::thumb::etag(&one.version(), true);
    let made = one.get("dark=1", &real).await;
    assert_eq!(made.status, 200, "not 'you have it': Docs then draws the real one");
    assert!(is_dark_of(&made.bytes, 40));
    assert_ne!(tag(&made), real);
    assert_ne!(tag(&made), starbase_design::thumb::etag(&one.version(), false), "nor for the light one");
    assert_eq!(one.get("dark=1", &tag(&made)).await.status, 304, "a browser that has it doesn't get it again");
    one.put("&dark=1", light(41)).await;
    for q in ["dark=1".to_string(), format!("exact=1&version={}&dark=1", one.version())] {
        let g = one.get(&q, &tag(&made)).await;
        assert_eq!((g.status, &g.bytes, tag(&g)), (200, &light(41), real.clone()), "{q}: exactly the one Docs drew");
    }
}

/// Anything that may be a picture, anything unreadable, any other kind of file: the answers of before.
#[tokio::test]
async fn any_doubt_keeps_the_light_preview() {
    let doc = |xml: &str| part("document", &format!("<w:body>{TEXT}{xml}</w:body>"));
    let with = |name: &str, bytes: &[u8]| docx(doc(""), &[(name, bytes.to_vec())]);
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(String::from_utf8(doc(DRAWING)).unwrap().encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let mut cut = plain();
    cut.truncate(cut.len() / 2);
    // Wrong bytes in the middle of the packed text: the check sum tells.
    let mut spoilt = plain();
    let at = spoilt.windows(17).position(|w| w == b"word/document.xml").unwrap() + 60;
    spoilt[at] ^= 0xFF;
    let far = format!("{}{DRAWING}", TEXT.repeat(3000));
    let cases: Vec<(&str, &str, Vec<u8>)> = vec![
        ("a photo", "a.docx", docx(doc(DRAWING), &[("word/media/image1.png", vec![1])])),
        ("a photo nobody uses", "a.docx", with("word/media/image1.png", &[1])),
        ("a photo kept elsewhere", "a.docx", with("pictures/one.PNG", &[1])),
        ("a chart", "a.docx", with("word/charts/chart1.xml", b"<c:chart/>")),
        ("a diagram", "a.docx", with("word/diagrams/data1.xml", b"<d/>")),
        ("an embedded file", "a.docx", with("word/embeddings/book.xlsx", &[1])),
        ("a shape", "a.docx", body(DRAWING)),
        ("a shape far down", "a.docx", body(&far)),
        ("an old shape", "a.docx", body("<w:p><w:r><w:pict/></w:r></w:p>")),
        ("an object", "a.docx", body("<w:p><w:r><w:object\n w:dxaOrig=\"1\"/></w:r></w:p>")),
        ("another prefix", "a.docx", body("<x:drawing/>")),
        ("no prefix", "a.docx", body("<drawing/>")),
        ("a very long prefix", "a.docx", body(&format!("<{}:drawing/>", "x".repeat(200)))),
        ("a page colour", "a.docx", docx(part("document", &format!(r#"<w:background w:color="102030"/><w:body>{TEXT}</w:body>"#)), &[])),
        ("a file in the file", "a.docx", body(r#"<w:altChunk r:id="rId1"/>"#)),
        ("a header picture", "a.docx", with("word/header1.xml", &part("hdr", DRAWING))),
        ("a footer picture", "a.docx", with("word/footer1.xml", &part("ftr", DRAWING))),
        ("a footnote picture", "a.docx", with("word/footnotes.xml", &part("footnotes", DRAWING))),
        ("a picture as bullet", "a.docx", with("word/numbering.xml", &part("numbering", "<w:numPicBullet><w:pict/></w:numPicBullet>"))),
        ("a main part by another name", "a.docx", with("word/document2.XML", &doc(DRAWING))),
        ("letters of two bytes", "a.docx", docx(utf16, &[])),
        ("words of its own", "a.docx", docx([b"<!DOCTYPE d [<!ENTITY p '&#60;w:drawing/>'>]>".to_vec(), doc("&p;")].concat(), &[])),
        ("unpacks past the limit", "a.docx", with("word/footnotes.xml", &vec![b' '; 33 << 20])),
        ("many parts past the limit together", "a.docx", {
            docx(doc(""), &[("word/a.xml", vec![b' '; 17 << 20]), ("word/b.xml", vec![b' '; 17 << 20])])
        }),
        ("a list of very many parts", "a.docx", {
            let names: Vec<String> = (0..2000).map(|i| format!("word/{i}.xml")).collect();
            docx(doc(""), &names.iter().map(|n| (n.as_str(), vec![])).collect::<Vec<_>>())
        }),
        ("parts that share their bytes", "a.docx", shared(3, 200_000)),
        ("many ends of the list", "a.docx", wrong_ends(plain(), 300)),
        ("a list for very big files", "a.docx", [b"PK\x06\x06".to_vec(), plain()].concat()),
        ("no zip", "a.docx", b"doc".to_vec()),
        ("half a zip", "a.docx", cut),
        ("a spoilt zip", "a.docx", spoilt),
        ("another zip", "a.docx", zip_of(&[("content.xml", b"<office/>".to_vec())])),
        ("over 8 MB", "a.docx", {
            let mut b = vec![0; 9 << 20];
            b.extend(plain());
            b
        }),
        ("an .odt", "a.odt", plain()),
        ("slides", "a.pptx", plain()),
    ];
    let mut wrong = vec![];
    for (what, name, bytes) in cases {
        let one = One::new(name, &bytes);
        one.put("", light(40)).await;
        let v = one.version();
        let g = one.get("dark=1", "").await;
        let same = (g.status, &g.bytes, tag(&g)) == (200, &light(40), starbase_design::thumb::etag(&v, false));
        let g = one.get(&format!("exact=1&version={v}&dark=1"), "").await;
        if !same || (g.status, g.json["error"].as_str()) != (404, Some("no picture of this version")) {
            wrong.push(what);
        }
    }
    assert!(wrong.is_empty(), "not the light one: {wrong:?}");
}

/// Saved since: the light preview is the old version's, and stays that.
#[tokio::test]
async fn an_older_preview_is_not_recoloured_under_the_new_version() {
    let one = One::new("Letter.docx", &plain());
    one.put("", light(40)).await;
    let (old, made) = (one.version(), tag(&one.get("dark=1", "").await));
    std::fs::write(one.app.store.full("Letter.docx"), body(TEXT)).unwrap();
    let v = one.version();
    assert_ne!(old, v);
    let g = one.get("dark=1", &made).await;
    assert_eq!(g.status, 404, "as before: a dark preview of an older version is all that could stand in");
    for v in [&old, &v] {
        assert_eq!(one.get(&format!("exact=1&version={v}&dark=1"), "").await.status, 404);
    }
}

#[tokio::test]
async fn only_who_may_see_the_document_gets_it() {
    let (app, ip, boss) = owned().await;
    let mut cookies = vec![];
    for name in ["ann", "vic", "eve"] {
        let pw = format!("{name}password1");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": pw})).await.status, 200);
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": pw})).await));
    }
    let [ann, vic, eve] = &cookies[..] else { panic!() };
    let up = send(&app, &ip, "POST", "/api/files?as_is=1&name=Letter.docx", ann, &[], plain()).await;
    let id = up.json["id"].as_str().unwrap().to_string();
    assert_eq!(post(&app, &ip, &format!("/api/files/{id}/sharing"), ann, json!({"people": {"vic": "view"}})).await.status, 200);
    let v = app.store.version_of(&app.store.full("ann/Letter.docx")).unwrap();
    assert_eq!(send(&app, &ip, "PUT", &format!("/api/files/{id}/thumb?version={v}"), ann, &[], light(40)).await.status, 200);
    for q in ["dark=1".to_string(), format!("exact=1&version={v}&dark=1")] {
        let ask = async |id: &str, who: &str, tag: &str| {
            send(&app, &ip, "GET", &format!("/api/files/{id}/thumb?{q}"), who, &[("if-none-match", tag)], vec![]).await
        };
        let mut made = String::new();
        for who in [ann, vic] {
            let g = ask(&id, who, "x").await;
            assert_eq!(g.status, 200);
            assert!(is_dark_of(&g.bytes, 40), "the owner, and somebody who may only view");
            made = tag(&g);
        }
        for who in [eve.as_str(), ""] {
            let (no, none) = (ask(&id, who, &made).await, ask("0123456789abcdef", who, &made).await);
            assert!(no.status >= 400);
            assert_eq!((no.status, &no.bytes), (none.status, &none.bytes), "as for a made-up file");
            assert!(!no.headers.contains_key("etag"));
        }
    }
    let _ = std::fs::remove_dir_all(&app.store.root);
}

/// A folder of old documents asks for all of them at once: every one is dark, none is refused for being late.
#[tokio::test]
async fn a_folder_of_old_documents_at_once() {
    let one = std::sync::Arc::new(One::new("Letter.docx", &plain()));
    one.put("", light(40)).await;
    let all: Vec<_> = (0..60)
        .map(|_| {
            let one = one.clone();
            tokio::spawn(async move { one.get("dark=1", "").await.bytes })
        })
        .collect();
    for g in all {
        assert!(is_dark_of(&g.await.unwrap(), 40));
    }
    let most = crate::old_previews::watch::MOST.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(most, 1, "one at a time");
}

/// The file, or its light preview, changed while this one was being made: not under the old version.
#[tokio::test]
async fn a_document_saved_meanwhile_gets_none() {
    let one = One::new("Letter.docx", &plain());
    let v = one.version();
    let made = |version: &str, light: &[u8]| crate::old_previews::made(&one.app.store, "Letter.docx", version, light);
    assert!(is_dark_of(&made(&v, &light(40)).unwrap(), 40));
    assert!(made(&v, b"no picture").is_none());
    std::fs::write(one.app.store.full("Letter.docx"), body(TEXT)).unwrap();
    assert!(made(&v, &light(40)).is_none(), "saved since");
    assert!(made(&one.version(), &light(40)).is_some());
    std::fs::remove_file(one.app.store.full("Letter.docx")).unwrap();
    assert!(made(&v, &light(40)).is_none(), "gone");
}

/// Another file put in its place while the preview is made: neither the one read nor the one there now may be another version.
#[tokio::test]
async fn both_the_file_read_and_the_file_there_now_are_this_version() {
    let one = One::new("Letter.docx", &plain());
    let full = one.app.store.full("Letter.docx");
    let swap = |bytes: Vec<u8>| {
        let (new, full) = (one.app.store.root.join("new"), full.clone());
        std::fs::write(&new, bytes).unwrap();
        let v = one.app.store.version_of(&new).unwrap();
        crate::old_previews::watch::MEANWHILE.set(Some(Box::new(move || std::fs::rename(new, full).unwrap())));
        v
    };
    let made = |version: &str| crate::old_previews::made(&one.app.store, "Letter.docx", version, &light(40));
    let read = one.version();
    let there = swap(body(TEXT));
    assert!(made(&read).is_none(), "another version is there now");
    assert_eq!(one.version(), there);
    let newer = swap(body(&TEXT.repeat(2)));
    assert!(made(&newer).is_none(), "an older version was read");
    assert_eq!(one.version(), newer);
    assert!(made(&newer).is_some());
}

/// The limits are never in the way of an ordinary document: every template of Starbase's own, and odd but honest ones.
#[tokio::test]
async fn ordinary_documents_are_within_the_limits() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../templates/files");
    let mut all: Vec<_> =
        std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "docx")).collect();
    all.sort();
    assert!(all.len() >= 10);
    let mut docs: Vec<_> = all.iter().map(|p| (p.display().to_string(), std::fs::read(p).unwrap())).collect();
    docs.push(("one part of 200 KB that unpacks to nothing".into(), shared(1, 200_000)));
    docs.push(("one wrong end after the right one".into(), wrong_ends(plain(), 1)));
    for (what, bytes) in docs {
        let one = One::new("Letter.docx", &bytes);
        assert!(crate::old_previews::made(&one.app.store, "Letter.docx", &one.version(), &light(40)).is_some(), "{what}");
    }
}

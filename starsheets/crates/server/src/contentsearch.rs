//! Search inside files: `GET /api/content-search?q=<text>`.
//!
//! Drive's search box also finds words inside documents. The home screen already matches file
//! names over the list it has loaded; this adds the files whose TEXT contains the words, each
//! with a short snippet around the match.
//!
//! - Text comes out of the Word, Excel and PowerPoint kinds the apps open (templates and files with
//!   macros too; `starbase_templates::kinds`) and .odt/.ods/.odp (the zip's XML, read with the same
//!   zip and XML readers the server already uses) and out of plain-text files (.txt, .md, .csv,
//!   .tsv, .json). PDF is not searched: there is no pure-Rust text extractor among the server's
//!   dependencies.
//! - The text of a file is kept (compressed; `kept.rs`) from the first search that looks at the file and
//!   read again when its size or modified time changes (so a save or upload is picked up by the next
//!   search; nothing runs in the background). It holds text only, never who may see it.
//! - A search runs beside everybody's saves (card 693), one at a time per person, and one file is unpacked at a
//!   time on the whole server.
//! - Who may see a hit is decided on every search with the same checks as the file list: the
//!   caller's own files and those shared with them by name (`Access::file_listed` and a role
//!   of at least View). Anyone-with-the-link files that are not in their list are not searched. The files
//!   take a while to read, so each hit is checked again right before the answer.
//! - With `&part=1` an answer comes after about [`PART`]: `{hits, next}`, and `&after=<next>` goes on from there;
//!   without `next` it was the last part. `unread`: how many files could not be read this time.
//! - Bounds: files over 25 MB are skipped, each file keeps its first 512 KB of text, a zip is
//!   read for at most 16 MB of XML in total, and a search returns at most 50 files.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{self, Read, Seek};
use std::os::unix::fs::MetadataExt;
#[cfg(test)]
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{HeaderMap, Response};
use serde_json::{Value, json};

use crate::auth::User;
use crate::sharing::{Access, Role};
use crate::store::{Store, failed_reads};
use crate::{App, Shared, error, listcache, lockstat, send_json, xmldoc};

mod kept;

const MAX_FILE: u64 = 25 * 1024 * 1024;
const MAX_TEXT: usize = 512 * 1024;
const MAX_XML: u64 = 16 * 1024 * 1024;
const MAX_HITS: usize = 50;
/// How long one part of a search goes on looking.
const PART: Duration = Duration::from_secs(2);
/// Characters of context kept each side of the match.
const AROUND: usize = 45;

/// One file is unpacked at a time, whoever searches: up to 25 MB of file and 16 MB of XML in memory. (Tokio's
/// lock, for its order: who came first goes first.)
static UNPACKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Ask {
    text: String,
    /// Stop after [`PART`] and say where to go on.
    part: bool,
    /// Only files with an id after this one.
    after: String,
}

struct Hit {
    id: String,
    path: String,
    snippet: String,
}

/// The route: `Some(answer)` for `/api/content-search`, `None` for anything else.
pub(crate) async fn route(
    app: &Shared,
    headers: &HeaderMap,
    m: &str,
    p: &[String],
    q: &HashMap<String, String>,
    me: Option<User>,
) -> Option<Response<Body>> {
    if p.len() != 1 || p[0] != "content-search" {
        return None;
    }
    if m != "GET" {
        return Some(error(405, "use GET"));
    }
    if app.auth && me.is_none() {
        return Some(error(401, "please sign in"));
    }
    let of = |k: &str| q.get(k).cloned().unwrap_or_default();
    let ask = Ask { text: of("q"), part: of("part") == "1", after: of("after") };
    let who = me.as_ref().map_or("", |u| u.username.as_str());
    let turn = listcache::turn(&format!("content-search\n{}\n{who}", app.store.root.display())).await;
    let (app, headers) = (app.clone(), headers.clone());
    let found = lockstat::spawn_blocking(move || {
        // Moved in here: the search goes on when the page that asked has gone, and so does its turn.
        let _turn = turn;
        search(&app, &headers, me.as_ref(), &ask)
    });
    Some(match found.await {
        Ok(Ok(v)) => send_json(&v, 200),
        Ok(Err((code, why))) => error(code, why),
        Err(_) => error(500, "server error"),
    })
}

fn may_open(a: &Access, id: &str) -> bool {
    a.file_listed(id) && a.file_role(id) >= Role::View
}

/// `{hits: [{id, snippet}]}`: the files `me` can see whose text contains the words, in the order of their
/// ids (so a file that comes or goes between two parts moves no other).
fn search(app: &App, headers: &HeaderMap, me: Option<&User>, ask: &Ask) -> Result<Value, (u16, &'static str)> {
    const BUSY: (u16, &str) = (503, "Starbase couldn't read its records a moment ago. Try again.");
    let store = &app.store;
    let needle = fold(ask.text.trim());
    match needle.chars().count() {
        0..2 => return Ok(json!({ "hits": [] })),
        2..=100 => {}
        _ => return Err((400, "That search is too long.")),
    }
    let start = Instant::now();
    let failed = failed_reads::count_here_but_locks();
    let a = Access::cached(store, app.auth, me, false);
    if failed_reads::count_here_but_locks() != failed {
        return Err(BUSY);
    }
    let mut files: Vec<(&String, &String)> = a.file_paths.iter().filter(|(id, p)| **id > ask.after && searchable(p)).collect();
    files.sort_unstable();
    let mut files = files.into_iter().filter(|(id, _)| may_open(&a, id)).peekable();
    let (mut hits, mut unread, mut next, mut swept) = (Vec::new(), 0, None, false);
    while let Some((id, path)) = files.next() {
        match text_of(store, id, path, &mut swept) {
            Ok(Some(text)) => {
                hits.extend(snippet(&text, &needle).map(|snippet| Hit { id: id.clone(), path: path.clone(), snippet }));
            }
            Ok(None) => {}
            Err(_) => unread += 1,
        }
        let over = start.elapsed() >= PART;
        #[cfg(test)]
        let over = over || hooks::at(store, "part");
        // Only after a file: every part gets further, however slow the disk is.
        if hits.len() >= MAX_HITS || (ask.part && over) {
            next = (ask.part && files.peek().is_some()).then_some(id);
            break;
        }
    }
    #[cfg(test)]
    hooks::at(store, "answer");
    if !hits.is_empty() {
        // Made before the lock is taken; nearly always it still counts under it.
        Access::cached(store, app.auth, me, false);
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let failed = failed_reads::count_here_but_locks();
        let now = crate::current_user(app, headers);
        let a = Access::cached(store, app.auth, now.as_ref(), false);
        if failed_reads::count_here_but_locks() != failed {
            return Err(BUSY);
        }
        if now.map(|u| u.id) != me.map(|u| u.id.clone()) {
            return Err((401, "please sign in"));
        }
        // The text was read at this path; the id may be somewhere else now.
        hits.retain(|h| a.file_paths.get(&h.id) == Some(&h.path) && may_open(&a, &h.id));
    }
    let hits: Vec<Value> = hits.iter().map(|h| json!({ "id": h.id, "snippet": h.snippet })).collect();
    let mut answer = json!({ "hits": hits });
    if let Some(next) = next {
        answer["next"] = json!(next);
    }
    if unread > 0 {
        answer["unread"] = json!(unread);
    }
    Ok(answer)
}

fn ext_of(path: &str) -> String {
    path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// How a file's text is read: every ending of one family the same way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Plain,
    Word,
    Excel,
    PowerPoint,
    OpenDocument,
}

/// The family of an ending (without its dot); None = not searched. What the apps open comes from the
/// one table, so a new ending there is searched too. The old binary formats and Rich Text have no
/// reader here.
fn family(ext: &str) -> Option<Family> {
    use starbase_templates::kinds::{FileKind, kind_of};
    match ext {
        "txt" | "md" | "csv" | "tsv" | "json" => Some(Family::Plain),
        "odt" | "ods" | "odp" => Some(Family::OpenDocument),
        "xls" => None,
        _ => match kind_of(&format!(".{ext}"))? {
            FileKind::Doc => Some(Family::Word),
            FileKind::Sheet => Some(Family::Excel),
            FileKind::Slides => Some(Family::PowerPoint),
            FileKind::Legacy | FileKind::Board => None,
        },
    }
}

fn searchable(path: &str) -> bool {
    !path.split('/').any(|p| p.starts_with('.')) && family(&ext_of(path)).is_some()
}

/// The file's text, the kept one when its size and time are unchanged. `Ok(None)`: no file there, or one too
/// big. `Err`: it is there and could not be read this time; nothing is kept of that.
fn text_of(store: &Store, id: &str, path: &str, swept: &mut bool) -> io::Result<Option<String>> {
    let stamp = |m: std::fs::Metadata| (m.mtime(), m.mtime_nsec(), m.len());
    let Some(full) = store.safe_file(path) else { return not_opened(store, path) };
    let Ok(now) = std::fs::symlink_metadata(full).map(stamp) else { return not_opened(store, path) };
    if now.2 > MAX_FILE {
        return Ok(None);
    }
    if let Some(text) = kept::get(id, now) {
        return Ok(Some(text));
    }
    #[cfg(test)]
    if hooks::at(store, "read") {
        return Err(io::ErrorKind::Other.into());
    }
    let _one = UNPACKING.blocking_lock();
    // Whoever had the turn before may have read this very file.
    if let Some(text) = kept::get(id, now) {
        return Ok(Some(text));
    }
    let Some(file) = store.open_safe(path) else { return not_opened(store, path) };
    let now = stamp(file.metadata()?);
    if now.2 > MAX_FILE {
        return Ok(None);
    }
    let text = extract(file, &ext_of(path))?;
    kept::put(id, now, &text, swept, || store.index());
    Ok(Some(text))
}

/// Why there is nothing to read at `path`: no file (`Ok`), or one that can't be opened.
fn not_opened(store: &Store, path: &str) -> io::Result<Option<String>> {
    match std::fs::symlink_metadata(store.full(path)) {
        Ok(_) if store.safe_file(path).is_some() => Err(io::ErrorKind::PermissionDenied.into()),
        Err(e) if !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Err(e),
        _ => Ok(None),
    }
}

/// The text of `file`, whose name ends in `ext`; empty for a damaged one. `Err`: the disk gave an error.
fn extract(file: impl Read + Seek, ext: &str) -> io::Result<String> {
    let raw = match family(ext) {
        None => return Ok(String::new()),
        Some(Family::Plain) => {
            let mut buf = Vec::new();
            file.take(MAX_TEXT as u64).read_to_end(&mut buf)?;
            String::from_utf8_lossy(&buf).into_owned()
        }
        Some(family) => {
            let failed = Cell::new(None);
            let text = zip_text(Noted(file, &failed), family, MAX_XML);
            if let Some(e) = failed.take() {
                return Err(e);
            }
            text.unwrap_or_default()
        }
    };
    // One line of single spaces, so a snippet reads cleanly and a match can't hide in a break.
    let mut out = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.len() > MAX_TEXT {
        let mut cut = MAX_TEXT;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
    }
    Ok(out)
}

/// A file that remembers that reading it failed: the zip reader's own errors don't tell a damaged document
/// from a disk that gave none of it.
struct Noted<'a, F>(F, &'a Cell<Option<io::Error>>);

impl<F: Read> Read for Noted<'_, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).inspect_err(|e| self.1.set(Some(e.kind().into())))
    }
}

impl<F: Seek> Seek for Noted<'_, F> {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

/// The text of an Office / OpenDocument file: its XML parts, paragraph by paragraph.
/// `budget`: the most bytes unpacked for the whole file.
fn zip_text(file: impl Read + Seek, family: Family, mut budget: u64) -> Option<String> {
    let mut zip = zip::ZipArchive::new(io::BufReader::new(file)).ok()?;
    let mut names: Vec<String> = zip
        .file_names()
        .filter(|n| match family {
            Family::Word => *n == "word/document.xml",
            Family::Excel => *n == "xl/sharedStrings.xml" || (n.starts_with("xl/worksheets/") && n.ends_with(".xml")),
            Family::PowerPoint => n.starts_with("ppt/slides/slide") && n.ends_with(".xml"),
            _ => *n == "content.xml",
        })
        .map(str::to_string)
        .collect();
    names.sort();
    names.truncate(300);
    let (paras, runs): (&[&str], &[&str]) = match family {
        Family::Word | Family::PowerPoint => (&["p"], &["t"]),
        Family::Excel => (&["si", "is"], &["t"]),
        _ => (&["p", "h"], &[]),
    };
    let mut out = String::new();
    for name in names {
        if budget == 0 || out.len() > MAX_TEXT {
            break;
        }
        let mut bytes = Vec::new();
        let Ok(mut part) = zip.by_name(&name) else { continue };
        let read = part.by_ref().take(budget).read_to_end(&mut bytes);
        drop(part);
        // What was unpacked counts, also when the part turns out to be unreadable.
        budget = budget.saturating_sub(bytes.len() as u64);
        if read.is_err() {
            continue;
        }
        let Ok(xml) = String::from_utf8(bytes) else { continue };
        let Some(doc) = xmldoc::parse(&xml) else { continue };
        // Each piece of text once, under the nearest paragraph around it.
        let mut last = None;
        for t in doc.descendants().filter(|n| n.is_text()) {
            let under = t.parent().map_or("", |p| p.tag_name().name());
            if !runs.is_empty() && !runs.contains(&under) {
                continue;
            }
            let Some(para) = t.ancestors().find(|n| paras.contains(&n.tag_name().name())) else { continue };
            if last.replace(para.id()) != Some(para.id()) {
                out.push(' ');
            }
            out.push_str(t.text().unwrap_or(""));
            if out.len() > MAX_TEXT {
                break;
            }
        }
        out.push(' ');
    }
    Some(out)
}

/// Lower-case, one char for one char (so positions line up with the original text).
fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// A short piece of `text` around the first match of `needle`, with "…" where it is cut.
fn snippet(text: &str, needle: &str) -> Option<String> {
    let low = fold(text);
    let at = low[..low.find(needle)?].chars().count();
    let from = at.saturating_sub(AROUND);
    let mut rest = text.chars().skip(from);
    let mut s: String = rest.by_ref().take(at - from + needle.chars().count() + AROUND).collect();
    if from > 0 {
        s.insert(0, '…');
    }
    if rest.next().is_some() {
        s.push('…');
    }
    Some(s)
}

/// Tests: something happens at a point of a search of one server folder.
#[cfg(test)]
pub(crate) mod hooks {
    use super::*;
    type Hook = Arc<dyn Fn(&str) -> bool + Send + Sync>;
    static HOOKS: LazyLock<Mutex<HashMap<std::path::PathBuf, Hook>>> = LazyLock::new(Default::default);

    /// `hook` is given the point: "read" (a file's text is about to be read; true = that read fails), "answer"
    /// (before the last look at who may see the hits), "part" (true = a part's time is over at once).
    pub(crate) fn set(store: &Store, hook: Hook) {
        HOOKS.lock().unwrap_or_else(|e| e.into_inner()).insert(store.root.clone(), hook);
    }

    pub(super) fn at(store: &Store, point: &str) -> bool {
        let hook = HOOKS.lock().unwrap_or_else(|e| e.into_inner()).get(&store.root).cloned();
        hook.is_some_and(|h| h(point))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{auth, sharing};
    use std::io::Write;

    pub(crate) fn zipped(path: &std::path::Path, parts: &[(&str, &str)]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, xml) in parts {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(xml.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    pub(crate) fn docx(path: &std::path::Path, runs: &[&str]) {
        let body: String = runs.iter().map(|r| format!("<w:r><w:t>{r}</w:t></w:r>")).collect();
        let xml = format!(r#"<w:document xmlns:w="w"><w:body><w:p>{body}</w:p></w:body></w:document>"#);
        zipped(path, &[("word/document.xml", &xml)]);
    }

    #[test]
    fn text_comes_out_of_each_kind_of_file() {
        let dir = crate::testapp::temp_folder("starsheets-cs");
        std::fs::create_dir_all(&dir).unwrap();
        // A word split over two runs is still one word.
        docx(&dir.join("a.docx"), &["The kan", "garoo jumped"]);
        zipped(&dir.join("b.xlsx"), &[("xl/sharedStrings.xml", r#"<sst xmlns="x"><si><t>Quarterly Kangaroo</t></si></sst>"#)]);
        zipped(
            &dir.join("c.pptx"),
            &[("ppt/slides/slide1.xml", r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>Slide kangaroo</a:t></a:r></a:p></p:sld>"#)],
        );
        zipped(&dir.join("d.odt"), &[("content.xml", r#"<o xmlns:t="t"><t:p>An <t:span>ODF</t:span> kangaroo</t:p></o>"#)]);
        std::fs::write(dir.join("e.md"), "# Notes\n\nthe  Kangaroo\nhops").unwrap();
        let got: Vec<String> = ["a.docx", "b.xlsx", "c.pptx", "d.odt", "e.md"].iter().map(|f| words(&dir.join(f))).collect();
        assert_eq!(got[0], "The kangaroo jumped");
        assert!(got[1..].iter().all(|t| t.to_lowercase().contains("kangaroo")), "{got:?}");
        assert_eq!(got[3], "An ODF kangaroo");
        assert_eq!(got[4], "# Notes the Kangaroo hops");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Card 340: every ending the apps open (the one table) is searched, or named here as not read.
    #[test]
    fn every_ending_the_apps_open_is_searched_or_named_as_not_read() {
        use starbase_templates::kinds::{FileKind, TABLE};
        // The old binary Office formats and Rich Text have no reader here, and boards are not read.
        const NOT_READ: [&str; 4] = [".doc", ".rtf", ".xls", ".kanban"];
        let dir = crate::testapp::temp_folder("starsheets-cs-kinds");
        std::fs::create_dir_all(&dir).unwrap();
        let mut wrong = Vec::new();
        for (ending, kind) in TABLE {
            for name in [format!("Plan{ending}"), format!("PLAN{}", ending.to_uppercase())] {
                let read = !NOT_READ.contains(&ending);
                if searchable(&name) != read {
                    wrong.push(format!("{name}: searched {}, wanted {read}", !read));
                    continue;
                }
                if !read {
                    continue;
                }
                let full = dir.join(&name);
                match (ending, kind) {
                    (".csv", _) => std::fs::write(&full, "a,kangaroo").unwrap(),
                    (".odt" | ".ods", _) => zipped(&full, &[("content.xml", r#"<o xmlns:t="t"><t:p>a kangaroo</t:p></o>"#)]),
                    // Two runs of one word; what was deleted under Track Changes and a field's code are no text.
                    (_, FileKind::Doc) => zipped(
                        &full,
                        &[(
                            "word/document.xml",
                            r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>a kan</w:t></w:r><w:r><w:t>garoo</w:t></w:r><w:del><w:r><w:delText>wombat</w:delText></w:r></w:del><w:r><w:instrText>PLATYPUS</w:instrText></w:r></w:p></w:body></w:document>"#,
                        )],
                    ),
                    (_, FileKind::Sheet) => zipped(&full, &[("xl/sharedStrings.xml", r#"<sst xmlns="x"><si><t>a kangaroo</t></si></sst>"#)]),
                    (_, FileKind::Slides) => zipped(
                        &full,
                        &[("ppt/slides/slide1.xml", r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>a kangaroo</a:t></a:r></a:p></p:sld>"#)],
                    ),
                    (_, FileKind::Board | FileKind::Legacy) => unreachable!("{ending} is read: write one here"),
                }
                let text = words(&full);
                if !text.contains("kangaroo") || text.contains("wombat") || text.contains("PLATYPUS") {
                    wrong.push(format!("{name}: read as {text:?}"));
                }
            }
        }
        // No app opens these, but their words are found.
        for name in ["a.odp", "a.txt", "a.md", "a.tsv", "a.json"] {
            assert!(searchable(name), "{name}");
        }
        for name in ["a.png", "a.zip", "docx", ".hidden/a.docx"] {
            assert!(!searchable(name), "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// One limit for a document's unpacked size in search: a part that can't be read counts too.
    #[test]
    fn one_limit_for_a_documents_unpacked_size_in_search() {
        let dir = crate::testapp::temp_folder("starsheets-cs-limit");
        std::fs::create_dir_all(&dir).unwrap();
        let good = r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>kangaroo</a:t></a:r></a:p></p:sld>"#;
        let first = b"<x>MARKED part one</x>".to_vec();
        let write = |name: &str, first: &[u8]| {
            let full = dir.join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&full).unwrap());
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for (part, bytes) in [("ppt/slides/slide1.xml", first), ("ppt/slides/slide2.xml", good.as_bytes())] {
                z.start_file(part, stored).unwrap();
                z.write_all(bytes).unwrap();
            }
            z.finish().unwrap();
            full
        };
        // Not text, and text that no longer matches its own check sum.
        let mut not_text = first.clone();
        not_text[3] = 0xFF;
        let damaged = write("b.pptx", &first);
        let mut raw = std::fs::read(&damaged).unwrap();
        let at = raw.windows(6).position(|w| w == b"MARKED").unwrap();
        raw[at] = b'N';
        std::fs::write(&damaged, raw).unwrap();
        let (one, both) = (good.len() as u64, (good.len() + first.len()) as u64);
        for (what, full) in [("readable", write("a.pptx", &first)), ("damaged", damaged), ("not text", write("c.pptx", &not_text))] {
            assert!(zip_text(open(&full), Family::PowerPoint, both).unwrap().contains("kangaroo"), "{what}: room for both parts");
            assert!(!zip_text(open(&full), Family::PowerPoint, one).unwrap().contains("kangaroo"), "{what}: the first part counts");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Paragraphs inside paragraphs (a text box) are read once, not once more for each level.
    #[test]
    fn a_paragraph_inside_others_is_read_once() {
        let dir = crate::testapp::temp_folder("starsheets-cs-nested");
        std::fs::create_dir_all(&dir).unwrap();
        let (open, close) = ("<w:p>".repeat(100), "</w:p>".repeat(100));
        let xml = format!(
            r#"<w:document xmlns:w="w"><w:p><w:r><w:t>before</w:t></w:r>{open}<w:r><w:t>kanga</w:t></w:r><w:r><w:t>roo</w:t></w:r>{close}<w:r><w:t>after</w:t></w:r></w:p></w:document>"#
        );
        zipped(&dir.join("a.docx"), &[("word/document.xml", &xml)]);
        assert_eq!(words(&dir.join("a.docx")), "before kangaroo after");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn words(full: &std::path::Path) -> String {
        extract(open(full), &ext_of(full.to_str().unwrap())).unwrap()
    }

    fn open(full: &std::path::Path) -> std::fs::File {
        std::fs::File::open(full).unwrap()
    }

    /// Such a part is left out, the rest is read.
    #[test]
    fn a_part_nested_beyond_any_document_is_left_out() {
        let dir = crate::testapp::temp_folder("starsheets-cs-deep");
        std::fs::create_dir_all(&dir).unwrap();
        let slide = |levels: usize, word: &str| {
            let (open, close) = ("<a:p>".repeat(levels), "</a:p>".repeat(levels));
            format!(r#"<p:sld xmlns:p="p" xmlns:a="a">{open}<a:r><a:t>{word}</a:t></a:r>{close}</p:sld>"#)
        };
        let parts = [slide(20_000, "wombat"), slide(200, "kangaroo")];
        zipped(&dir.join("a.pptx"), &[("ppt/slides/slide1.xml", &parts[0]), ("ppt/slides/slide2.xml", &parts[1])]);
        assert_eq!(words(&dir.join("a.pptx")), "kangaroo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn words_nested_by_hand_are_found() {
        let dir = crate::testapp::temp_folder("starsheets-cs-by-hand");
        std::fs::create_dir_all(&dir).unwrap();
        let xml = crate::template_copy::tests::doc(&crate::xmldoc::tests::nested_by_hand("kangaroo"));
        zipped(&dir.join("a.docx"), &[("word/document.xml", &xml)]);
        assert_eq!(words(&dir.join("a.docx")), "kangaroo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A damaged document has no text; one the disk gives an error for says so.
    #[test]
    fn a_disk_error_is_not_a_document_without_words() {
        struct Bad;
        impl Read for Bad {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::TimedOut.into())
            }
        }
        impl Seek for Bad {
            fn seek(&mut self, _: io::SeekFrom) -> io::Result<u64> {
                Ok(1_000)
            }
        }
        for ext in ["docx", "ods", "txt"] {
            assert_eq!(extract(Bad, ext).unwrap_err().kind(), io::ErrorKind::TimedOut, "{ext}");
            assert!(!extract(io::Cursor::new(b"not a zip"), ext).unwrap().contains("kangaroo"), "{ext}");
        }
    }

    #[test]
    fn snippets_are_short_and_marked_where_cut() {
        let long = format!("{} Kangaroo {}", "a".repeat(200), "b".repeat(200));
        let s = snippet(&long, &fold("kangaroo")).unwrap();
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("Kangaroo") && s.chars().count() < 120, "{s}");
        assert_eq!(snippet("a kangaroo", &fold("kangaroo")).as_deref(), Some("a kangaroo"));
        assert_eq!(snippet("nothing here", &fold("kangaroo")), None);
        assert_eq!(snippet("Ein GRÜNES Känguru İm Zoo", &fold("KÄNGURU i")).as_deref(), Some("Ein GRÜNES Känguru İm Zoo"));
    }

    /// Through the real router: signed-in people, an owner's document, a stranger, a person it is shared with.
    #[tokio::test]
    async fn only_people_who_can_open_a_file_find_its_words() {
        let (app, ip, boss) = crate::tests::owned().await;
        for u in ["ann", "bob", "cy"] {
            let g = crate::tests::post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": format!("{u}password")})).await;
            assert_eq!(g.status, 200);
        }
        let login = |u: &'static str| {
            let (app, ip) = (app.clone(), ip.clone());
            async move {
                crate::tests::cookie_of(
                    &crate::tests::post(&app, &ip, "/api/login", "", json!({"username": u, "password": format!("{u}password")})).await,
                )
            }
        };
        let (ann, bob, cy) = (login("ann").await, login("bob").await, login("cy").await);
        docx(&app.store.full("ann/Plan.docx"), &["A kangaroo in the plan"]);
        std::fs::write(app.store.full("ann/Other.txt"), "nothing to see").unwrap();
        let ids: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
        let id = ids["ann/Plan.docx"].clone();
        let ask = |who: &str, q: &str| {
            let (app, ip, who, q) = (app.clone(), ip.clone(), who.to_string(), q.to_string());
            async move { crate::tests::send(&app, &ip, "GET", &format!("/api/content-search?q={q}"), &who, &[], vec![]).await }
        };
        let hit =
            |g: &crate::tests::Got| g.json["hits"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // The owner of the file, and the server's owner.
        let g = ask(&ann, "KANGAROO").await;
        assert_eq!((g.status, hit(&g)), (200, vec![id.clone()]), "{:?}", g.json);
        assert!(g.json["hits"][0]["snippet"].as_str().unwrap().contains("kangaroo"));
        assert_eq!(hit(&ask(&boss, "kangaroo").await), vec![id.clone()]);
        // A stranger finds nothing.
        assert_eq!(hit(&ask(&bob, "kangaroo").await), Vec::<String>::new());
        // Shared with Bob: Bob finds it, Cy still doesn't.
        let share = sharing::Share { people: [("bob".to_string(), Role::View)].into(), link: Role::None, ..Default::default() };
        sharing::set(&app.store, sharing::Item::File(&id), &share).unwrap();
        assert_eq!(hit(&ask(&bob, "kangaroo").await), vec![id.clone()]);
        assert_eq!(hit(&ask(&cy, "kangaroo").await), Vec::<String>::new());
        // A template is found the same way: by its owner, not by the others.
        docx(&app.store.full("ann/Form.dotx"), &["A platypus in the template"]);
        let index: HashMap<String, String> = app.store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
        assert_eq!(hit(&ask(&ann, "platypus").await), vec![index["ann/Form.dotx"].clone()]);
        for other in [&bob, &cy] {
            assert_eq!(hit(&ask(other, "platypus").await), Vec::<String>::new());
        }
        // Signed out, a word too short, and a save is picked up.
        assert_eq!(ask("", "kangaroo").await.status, 401);
        assert_eq!(hit(&ask(&ann, "k").await), Vec::<String>::new());
        docx(&app.store.full("ann/Plan.docx"), &["A wombat now"]);
        assert_eq!(hit(&ask(&ann, "kangaroo").await), Vec::<String>::new());
        assert_eq!(hit(&ask(&ann, "wombat").await), vec![id]);
        let _ = auth::users(&app.store);
        let _ = std::fs::remove_dir_all(&app.store.root);
    }
}

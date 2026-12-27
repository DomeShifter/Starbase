//! A dark preview for a document that only has a light one (card 638): saved before Docs drew both,
//! and not opened since by somebody who may change it. Made from the light one when nothing in the
//! file is a picture, for a picture's colours are never turned. Any doubt: no dark one, and the light
//! one is shown as before. Nothing is kept on disk, so it can't take the place of the one Docs draws.

use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::store::Store;
use crate::summary::MAX_BYTES;
use crate::thumbs::{MAX_READ, png_of};

/// The end of its address tag, other than the real one's: Docs still sees that that one is missing.
/// A browser that has this version's is not sent it again, so another way of making it needs another tag.
pub const TAG: &str = "dark-made";

/// Elements that draw something else than text, lines and fills, or bring a page of their own.
const DRAWN: [&[u8]; 5] = [b"drawing", b"pict", b"object", b"background", b"altChunk"];
/// Folders of a Word file for pictures and other files.
const FILES: [&str; 4] = ["media", "charts", "diagrams", "embeddings"];
/// Links between the parts, and fonts.
const HARMLESS: [&str; 4] = ["rels", "odttf", "ttf", "otf"];
/// The longest element name looked at. Word's are far shorter.
const MAX_NAME: usize = 64;
/// More parts than any document has. The list of them alone takes far more memory than the file.
const MAX_PARTS: usize = 2000;
/// What may be read beyond the file's own length: a reader looks for the list at the end, and reads that twice.
const MARGIN: u64 = 64 * 1024;

/// Whether a file of this name can have one: Word files only.
pub fn can(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".docx")
}

/// The dark preview of the document at `path` made from `light`, the kept light one of `version`.
/// `None`: there may be a picture in it, or it isn't this version (any more).
pub fn made(store: &Store, path: &str, version: &str, light: &[u8]) -> Option<Vec<u8>> {
    let mut file = store.open_safe(path)?;
    let mut bytes = Vec::new();
    if file.metadata().ok()?.len() > MAX_READ || file.by_ref().take(MAX_READ + 1).read_to_end(&mut bytes).ok()? as u64 > MAX_READ {
        return None;
    }
    if !only_text(&bytes) {
        return None;
    }
    let dark = turned(light)?;
    #[cfg(test)]
    watch::meanwhile();
    // Read without the store's lock: what was read is still this version, and so is the file there now.
    let same = Store::file_version(&file.metadata().ok()?) == version && store.version_of(&store.safe_file(path)?).is_ok_and(|v| v == version);
    same.then_some(dark)
}

/// The bytes of a file, read about once in all: an ordinary document needs no more, however it was
/// saved. So the time is limited by the file's length, whatever its list says is where.
struct Once<'a> {
    file: Cursor<&'a [u8]>,
    left: u64,
}

impl Read for Once<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        let rest = self.left.checked_sub(n as u64);
        self.left = rest.unwrap_or(0);
        rest.map(|_| n).ok_or_else(|| std::io::Error::other("read more than once"))
    }
}

impl Seek for Once<'_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

/// Whether these are the bytes of a Word file in which nothing is, or may be, a picture. Reads no
/// further than the first doubt, and never more than [`MAX_BYTES`] unpacked in all, or [`Once`] as it is.
fn only_text(bytes: &[u8]) -> bool {
    // Each part has one of these marks in the list at the end.
    if bytes.windows(4).filter(|w| w == b"PK\x01\x02").nth(MAX_PARTS).is_some() {
        return false;
    }
    // The other kind of list, for files over 4 GB: it may name any number of parts.
    if bytes.windows(4).any(|w| w == b"PK\x06\x06") {
        return false;
    }
    let once = Once { file: Cursor::new(bytes), left: bytes.len() as u64 + MARGIN };
    let Ok(mut zip) = zip::ZipArchive::new(once) else { return false };
    let mut texts = Vec::new();
    let mut word = false;
    for i in 0..zip.len() {
        let Some(name) = zip.name_for_index(i).map(str::to_ascii_lowercase) else { return false };
        let (folder, last) = name.rsplit_once('/').unwrap_or(("", &name));
        if folder.split('/').any(|f| FILES.contains(&f)) {
            return false;
        }
        let end = last.rsplit_once('.').map_or("", |(_, end)| end);
        // A picture of the whole file for a file manager: not on the page.
        let cover = folder == "docprops" && last.starts_with("thumbnail.");
        if end == "xml" {
            word |= folder == "word";
            texts.push(i);
        } else if !(last.is_empty() || cover || HARMLESS.contains(&end)) {
            return false;
        }
    }
    let mut left = MAX_BYTES;
    word && texts.into_iter().all(|i| zip.by_index(i).is_ok_and(|part| draws_nothing(part, &mut left)))
}

/// Whether none of [`DRAWN`] is in this XML, whatever its prefix. `left`: the bytes that may still be read.
fn draws_nothing(mut xml: impl Read, left: &mut u64) -> bool {
    let mut buf = vec![0; 64 * 1024];
    let mut name = Vec::with_capacity(MAX_NAME);
    let mut in_name = false;
    loop {
        let n = match xml.read(&mut buf) {
            Ok(0) => return true,
            Ok(n) => n,
            Err(_) => return false,
        };
        let Some(rest) = left.checked_sub(n as u64) else { return false };
        *left = rest;
        for &b in &buf[..n] {
            match b {
                // Two bytes a letter: the names can't be read like this.
                0 => return false,
                b'<' => {
                    name.clear();
                    in_name = true;
                }
                _ if !in_name => {}
                b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>' => {
                    let own = name.rsplit(|&b| b == b':').next().unwrap_or_default();
                    // `<!DOCTYPE`: names of its own could stand for anything.
                    if DRAWN.contains(&own) || name.starts_with(b"!D") {
                        return false;
                    }
                    in_name = false;
                }
                _ if name.len() == MAX_NAME => return false,
                _ => name.push(b),
            }
        }
    }
}

/// The light preview with every colour as Docs has it on its usual dark page. `None`: not a whole picture.
fn turned(light: &[u8]) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory_with_format(light, image::ImageFormat::Png).ok()?.to_rgba8();
    for p in img.pixels_mut() {
        let [r, g, b, 255] = p.0 else { return None };
        let [r, g, b] = ink([r, g, b]);
        p.0 = [r, g, b, 255];
    }
    png_of(&image::DynamicImage::ImageRgba8(img)).ok()
}

/// The grey of Docs' usual dark page.
const PAPER: i32 = 51;

/// Docs' rule for a colour on that page (`RenderOptions::ink` in its engine, which the server doesn't
/// have): the lightness turned and the hue kept, then lifted so that black is the paper.
fn ink(c: [u8; 3]) -> [u8; 3] {
    let shift = 255 - i32::from(c[0].max(c[1]).max(c[2])) - i32::from(c[0].min(c[1]).min(c[2]));
    c.map(|v| (PAPER + (i32::from(v) + shift).clamp(0, 255) * (255 - PAPER) / 255) as u8)
}

/// For the tests: something that happens to the file while its preview is made, and how many are made at once.
#[cfg(test)]
pub(crate) mod watch {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    thread_local! {
        pub(crate) static MEANWHILE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    }
    static NOW: AtomicUsize = AtomicUsize::new(0);
    pub(crate) static MOST: AtomicUsize = AtomicUsize::new(0);

    pub(super) fn meanwhile() {
        if let Some(act) = MEANWHILE.with(|m| m.borrow_mut().take()) {
            act();
        }
    }

    /// Counted from here until it is dropped.
    pub(crate) struct Busy;
    impl Busy {
        pub(crate) fn new() -> Busy {
            MOST.fetch_max(NOW.fetch_add(1, SeqCst) + 1, SeqCst);
            Busy
        }
    }
    impl Drop for Busy {
        fn drop(&mut self) {
            NOW.fetch_sub(1, SeqCst);
        }
    }
}

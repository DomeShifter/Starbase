//! Preview pictures for the home screen: the top-left corner of a spreadsheet (its active sheet),
//! drawn on the server so every file has one, also files changed outside StarSheets or never
//! opened here.
//!
//! Cheap on purpose: only about 20 rows × 6 columns are drawn (a few milliseconds), one picture at
//! a time. A file being edited gets a new picture at most once a minute and when the last person
//! leaves, drawn from the copy its live room already holds; other files get theirs the first time
//! someone asks, from the file on disk. Each picture is kept in `.starsheets/thumbs/<id>.png` with
//! the file version it shows (`<id>.ver`), so it's only drawn again after the file changes. Files
//! over MAX_READ get no picture (the app shows a plain icon) rather than being read just for it.
//!
//! Documents (StarDocs) can't be drawn here: StarDocs sends a picture of the top of page 1 after
//! each save (`take`), kept the same way and only shown while it matches the file on disk.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use gridcraft_engine::model::Workbook;
use tokio::sync::{Semaphore, SemaphorePermit};

use crate::sharing::Role;
use crate::store::{Bad, Store};

/// The picture's size in pixels (drawn by starsheets_sync::thumb, shared with the desktop app).
pub use starsheets_sync::thumb::{HEIGHT, WIDTH};
/// Goes up whenever the drawing changes, so pictures kept by an older server (and browsers'
/// copies, through the ETag) are drawn again rather than shown until the file next changes.
pub const DRAW_TAG: &str = starbase_design::thumb::DRAW_TAG;
/// Files bigger than this aren't read only to draw a picture.
pub const MAX_READ: u64 = 8 * 1024 * 1024;

/// One picture at a time, opening the file included (security review #11): many preview
/// requests at once each unpacking a file (up to GridCraft's 1 GB limit for one package) could
/// otherwise use up the server's memory. Opening only for a picture can't be limited more
/// tightly without a change in GridCraft (its zip limits are fixed constants).
static DRAWING: Mutex<()> = Mutex::new(());
/// Files waiting to be opened for a picture, and the most that may wait.
static WAITING: AtomicUsize = AtomicUsize::new(0);
const MAX_WAITING: usize = 16;
static VIDEO_DRAWING: Mutex<()> = Mutex::new(());
static VIDEO_WAITING: AtomicUsize = AtomicUsize::new(0);

struct Waiting(&'static AtomicUsize);

impl Waiting {
    fn enter(count: &'static AtomicUsize, most: usize) -> Result<Self, String> {
        let waiting = Self(count);
        if count.fetch_add(1, Ordering::Relaxed) >= most {
            return Err("too many pictures waiting".into());
        }
        Ok(waiting)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn dir(store: &Store) -> PathBuf {
    store.meta().join("thumbs")
}

/// File names of a kept picture and of its version note: a document's dark picture (drawn by
/// StarDocs with dark paper and light text, its pictures untouched: card 258) is kept beside the
/// light one.
fn names(file: &str, dark: bool) -> (String, String) {
    let look = if dark { ".dark" } else { "" };
    (format!("{file}{look}.png"), format!("{file}{look}.ver"))
}

/// The kept picture of `file` if it shows `version`.
pub fn cached(store: &Store, file: &str, version: &str) -> Option<Vec<u8>> {
    cached_look(store, file, version, false)
}

/// The kept light or dark picture of `file` if it shows `version`.
pub fn cached_look(store: &Store, file: &str, version: &str, dark: bool) -> Option<Vec<u8>> {
    let d = dir(store);
    let (png, ver) = names(file, dark);
    (std::fs::read_to_string(d.join(ver)).ok()?.trim() == format!("{DRAW_TAG}/{version}")).then(|| std::fs::read(d.join(png)).ok()).flatten()
}

/// The kept light or dark picture of `file` whatever version it shows, with that version: a
/// document's old picture stays in Drive until the new one arrives (card 266), instead of the
/// generic icon.
pub fn stale_look(store: &Store, file: &str, dark: bool) -> Option<(Vec<u8>, String)> {
    let d = dir(store);
    let (png, ver) = names(file, dark);
    let tag = std::fs::read_to_string(d.join(ver)).ok()?;
    let version = tag.trim().strip_prefix(&format!("{DRAW_TAG}/"))?.to_string();
    Some((std::fs::read(d.join(png)).ok()?, version))
}

/// Keeps a picture of `file` at `version`.
pub fn keep(store: &Store, file: &str, version: &str, png: &[u8]) -> std::io::Result<()> {
    keep_look(store, file, version, png, false)
}

/// Keeps a light or dark picture of `file` at `version`.
fn keep_look(store: &Store, file: &str, version: &str, png: &[u8], dark: bool) -> std::io::Result<()> {
    let d = dir(store);
    std::fs::create_dir_all(&d)?;
    let (name, ver) = names(file, dark);
    let tmp = d.join(format!(".{name}.tmp"));
    std::fs::write(&tmp, png)?;
    std::fs::rename(&tmp, d.join(name))?;
    std::fs::write(d.join(ver), format!("{DRAW_TAG}/{version}"))
}

/// Biggest picture StarDocs may send, in bytes and pixels (twice the size we show).
pub const MAX_UPLOAD: usize = 1024 * 1024;
pub const MAX_UPLOAD_W: u32 = 2 * WIDTH;
pub const MAX_UPLOAD_H: u32 = 2 * HEIGHT;

/// Width and height of a PNG, from its header (no decoding), or why it isn't one.
pub fn png_size(png: &[u8]) -> Result<(u32, u32), &'static str> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 33 || !png.starts_with(SIGNATURE) || &png[12..16] != b"IHDR" {
        return Err("That isn't a PNG picture.");
    }
    let be = |i: usize| u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]);
    Ok((be(16), be(20)))
}

/// A picture of document `file` (at `path`) sent by StarDocs after saving `version`; `role` is
/// what the sender may do with the file, `dark` whether it is the dark-mode picture. Kept only if it
/// still shows the file on disk.
pub fn take(store: &Store, role: Role, file: &str, path: &str, version: &str, png: &[u8], dark: bool) -> Result<(), Bad> {
    // Card 356 S2: the role first (no access answers like a made-up file), then the file type.
    if role == Role::None {
        return Err(Bad::new(404, "no such file"));
    }
    if role < Role::Edit {
        return Err(Bad::new(403, "You can only view that."));
    }
    if !crate::store::is_doc(path) {
        return Err(Bad::new(400, "Only documents take a picture; spreadsheets are drawn by the server."));
    }
    if png.len() > MAX_UPLOAD {
        return Err(Bad::new(413, "picture too large"));
    }
    let (w, h) = png_size(png).map_err(|e| Bad::new(400, e))?;
    if w == 0 || h == 0 || w > MAX_UPLOAD_W || h > MAX_UPLOAD_H {
        return Err(Bad::new(400, format!("The picture must be at most {MAX_UPLOAD_W} × {MAX_UPLOAD_H} pixels.")));
    }
    let now = store.version_of(&store.full(path)).map_err(|_| Bad::new(404, "no such file"))?;
    if now != version {
        return Err(Bad::new(409, "The document changed since; this picture is out of date."));
    }
    keep_look(store, file, version, png, dark).map_err(|_| Bad::new(500, "couldn't keep the picture"))
}

pub fn forget(store: &Store, file: &str) {
    let d = dir(store);
    for dark in [false, true] {
        let (png, ver) = names(file, dark);
        let _ = std::fs::remove_file(d.join(png));
        let _ = std::fs::remove_file(d.join(ver));
    }
}

/// Opens a spreadsheet file's bytes (xlsx, csv, ods…) or a Kanban board's and draws it.
/// `region`: whose dates a text file holds ([`crate::text_region`]).
pub fn from_bytes(name: &str, bytes: &[u8], region: &starsheets_sync::InputLocale) -> Result<Vec<u8>, String> {
    // Each waiting request holds its file's bytes (up to MAX_READ): past a few, say "not now"
    // (the app shows a plain icon and asks again another time).
    let waiting = Waiting::enter(&WAITING, MAX_WAITING)?;
    let _one = DRAWING.lock().unwrap_or_else(|e| e.into_inner());
    drop(waiting);
    if crate::store::is_board(name) {
        return starsheets_sync::thumb::draw_board(bytes);
    }
    let s = crate::text_region::open(name, bytes, region)?;
    let wb = s.active().map(|d| d.wb.clone()).ok_or("nothing opened")?;
    drop(s);
    draw_one(&wb)
}

/// Drive and Photos share a poster for this file version. Only one video decoder runs at a time.
/// Callers check access before looking up the poster, including when it is already cached.
pub fn video_poster(store: &Store, id: &str, path: &str, version: &str) -> Result<Vec<u8>, String> {
    if let Some(png) = cached(store, id, version) {
        return Ok(png);
    }
    let waiting = Waiting::enter(&VIDEO_WAITING, MAX_WAITING)?;
    let _one = VIDEO_DRAWING.lock().unwrap_or_else(|e| e.into_inner());
    drop(waiting);
    if let Some(png) = cached(store, id, version) {
        return Ok(png);
    }
    let file = store.open_safe(path).ok_or("no such video")?;
    if file.metadata().ok().is_none_or(|m| Store::file_version(&m) != version) {
        return Err("video changed".into());
    }
    let png = crate::photolink::extract_poster(file)?;
    if store.safe_file(path).and_then(|p| store.version_of(&p).ok()).as_deref() != Some(version) {
        return Err("video changed".into());
    }
    let _ = keep(store, id, version, &png);
    Ok(png)
}

/// Draws the top-left corner of the active sheet as a PNG.
pub fn draw(wb: &Workbook) -> Result<Vec<u8>, String> {
    let _one = DRAWING.lock().unwrap_or_else(|e| e.into_inner());
    draw_one(wb)
}

/// [`draw`], with DRAWING already held.
fn draw_one(wb: &Workbook) -> Result<Vec<u8>, String> {
    starsheets_sync::thumb::draw(wb)
}

/// Tile pictures of photos and PDFs are TILE_W × TILE_H (the Drive card's shape).
pub const TILE_W: u32 = 360;
pub const TILE_H: u32 = 240;
/// PDFs bigger than this get the PDF icon rather than being read for a picture.
pub const MAX_PDF: u64 = 64 * 1024 * 1024;
/// One PDF at a time (its own turn: a slow PDF never holds up spreadsheet pictures).
static PDF: Semaphore = Semaphore::const_new(1);
static PDF_WAITING: AtomicUsize = AtomicUsize::new(0);
/// The most PDFs that wait for their turn. Drive's page asks for four pictures at a time, so this is
/// room for sixteen people who open a folder of new PDFs together.
pub const MAX_PDF_WAITING: usize = 64;

/// The turn to draw one PDF. Those who wait hold no thread, and one who left the page waits no more.
pub async fn pdf_turn() -> Result<SemaphorePermit<'static>, String> {
    let _waiting = Waiting::enter(&PDF_WAITING, MAX_PDF_WAITING)?;
    PDF.acquire().await.map_err(|e| e.to_string())
}

#[cfg(test)]
pub fn pdfs_waiting() -> usize {
    PDF_WAITING.load(Ordering::Relaxed)
}

/// A photo's thumbnail (JPEG or PNG, any size, already upright) as a Drive tile: scaled to
/// cover TILE_W × TILE_H and cut to it around the middle, as Google Drive shows photos.
pub fn tile(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = img.resize_to_fill(TILE_W, TILE_H, image::imageops::FilterType::Triangle);
    png_of(&image::DynamicImage::ImageRgba8(img.to_rgba8()))
}

pub(crate) fn png_of(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// The top of the first page of the PDF at `path` (id `file`) as a tile ([`draw_pdf`]), drawn apart from
/// the server ([`crate::photolink::pdf_tile`]). Called with [`pdf_turn`] held. One that can't be drawn
/// is remembered (no_picture.rs).
pub fn from_pdf(store: &Store, file: &str, path: &str) -> Result<Vec<u8>, String> {
    let open = store.open_safe(path).ok_or("no such file")?;
    let m = open.metadata().map_err(|e| e.to_string())?;
    let drawn = crate::photolink::pdf_tile(store, open)?;
    if drawn.is_err() {
        crate::no_picture::remember(store, file, &m);
    }
    drawn
}

/// The top of a PDF's first page, TILE_W wide, on white (cut to TILE_H, as Drive shows it).
pub(crate) fn draw_pdf(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    use hayro::hayro_syntax::Pdf;
    let pdf = Pdf::new(bytes).map_err(|e| format!("not a readable PDF: {e:?}"))?;
    let pages = pdf.pages();
    let page = pages.first().ok_or("the PDF has no pages")?;
    let (w, h) = page.render_dimensions();
    if !(w >= 1.0 && h >= 1.0) {
        return Err("the first page has no size".into());
    }
    // TILE_W wide; a very long, thin page is drawn smaller so the pixmap stays small.
    let scale = (TILE_W as f32 / w).min(4.0 * TILE_H as f32 / h).max(0.01);
    let settings = hayro::PixmapSettings { x_scale: scale, y_scale: scale, bg_color: hayro::vello_cpu::color::palette::css::WHITE };
    let pix = hayro::render(page, &hayro::RenderCache::new(), &Default::default(), &hayro::RenderSettings::default(), &settings);
    let png = pix.into_png().map_err(|e| format!("{e:?}"))?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let (iw, ih) = (img.width(), img.height());
    png_of(&img.crop_imm(0, 0, iw.min(TILE_W), ih.min(TILE_H)))
}

#[cfg(test)]
mod tests {
    /// A one-page PDF (200 × 100 pt) with a black box in its top-left corner.
    fn tiny_pdf() -> Vec<u8> {
        let content = "0 0 0 rg 0 50 100 50 re f";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for o in offs {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).bytes());
        out
    }

    #[test]
    fn draws_the_top_of_a_pdfs_first_page() {
        let png = super::draw_pdf(tiny_pdf()).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        // 200 × 100 pt drawn TILE_W wide: 360 × 180 (shorter than a tile: not cut).
        assert_eq!((img.width(), img.height()), (super::TILE_W, 180));
        assert!(img.get_pixel(10, 10).0[0] < 50, "the black box (top left)");
        assert!(img.get_pixel(350, 170).0[0] > 200, "white page");
    }

    #[test]
    fn a_broken_pdf_is_an_error_not_a_crash() {
        assert!(super::draw_pdf(b"%PDF-1.4 nothing here".to_vec()).is_err());
        assert!(super::draw_pdf(Vec::new()).is_err());
    }

    #[test]
    fn photo_tiles_cover_the_card() {
        // A tall picture (portrait) becomes a full tile, cut around the middle.
        let mut tall = image::RgbImage::from_pixel(100, 300, image::Rgb([255, 0, 0]));
        for y in 140..160 {
            for x in 0..100 {
                tall.put_pixel(x, y, image::Rgb([0, 0, 255]));
            }
        }
        let mut src = std::io::Cursor::new(Vec::new());
        tall.write_to(&mut src, image::ImageFormat::Png).unwrap();
        let png = super::tile(src.get_ref()).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((img.width(), img.height()), (super::TILE_W, super::TILE_H));
        assert!(img.get_pixel(180, 120).0[2] > 200, "the middle stays in view");
    }

    #[test]
    fn draws_a_small_png() {
        let png =
            super::from_bytes("t.csv", b"Name,Amount\nRent,1200\nFood,350.5\nA long piece of text that runs on,\n", &Default::default()).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert!(png.len() < 60_000, "{} bytes", png.len());
        // Something dark was drawn (the text), not just a white page with lines.
        let pm = tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert!(pm.data().chunks(4).any(|p| p[0] < 100), "no text");
        assert_eq!((pm.width(), pm.height()), (super::WIDTH, super::HEIGHT));
    }

    use crate::sharing::Role;
    use crate::store::Store;

    fn png(w: u32, h: u32) -> Vec<u8> {
        tiny_skia::Pixmap::new(w, h).unwrap().encode_png().unwrap()
    }

    #[test]
    fn takes_a_documents_picture() {
        let dir = crate::testapp::temp_folder("starsheets-thumbs");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Letter.docx"), b"doc").unwrap();
        std::fs::write(dir.join("a.xlsx"), b"sheet").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let v = store.version_of(&store.full("Letter.docx")).unwrap();
        let pic = png(super::WIDTH, super::HEIGHT);
        let code = |role, path: &str, version: &str, png: &[u8]| super::take(&store, role, "d1", path, version, png, false).err().map(|b| b.code);
        assert_eq!(code(Role::Edit, "a.xlsx", &v, &pic), Some(400), "not a document");
        assert_eq!(code(Role::View, "Letter.docx", &v, &pic), Some(403), "viewer");
        assert_eq!(code(Role::None, "Letter.docx", &v, &pic), Some(404), "no access: like a made-up file (card 356 S2)");
        assert_eq!(code(Role::View, "a.xlsx", &v, &pic), Some(403), "a viewer is refused before the type check (card 356 S2)");
        assert_eq!(code(Role::Edit, "Letter.docx", "1-2", &pic), Some(409), "older version");
        assert_eq!(code(Role::Edit, "Letter.docx", &v, b"GIF89a, not a png at all, honestly"), Some(400), "not a png");
        assert_eq!(code(Role::Edit, "Letter.docx", &v, &png(super::MAX_UPLOAD_W + 1, 10)), Some(400), "too wide");
        assert_eq!(code(Role::Edit, "Letter.docx", &v, &png(10, super::MAX_UPLOAD_H + 1)), Some(400), "too tall");
        let mut zero = pic.clone();
        zero[16..20].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(code(Role::Edit, "Letter.docx", &v, &zero), Some(400), "zero width");
        let mut big = pic.clone();
        big.resize(super::MAX_UPLOAD + 1, 0);
        assert_eq!(code(Role::Edit, "Letter.docx", &v, &big), Some(413), "too big");
        assert_eq!(super::cached(&store, "d1", &v), None, "nothing kept from refused pictures");
        assert_eq!(code(Role::Edit, "Letter.docx", &v, &pic), None);
        assert_eq!(super::cached(&store, "d1", &v), Some(pic.clone()));
        // The dark picture (card 258) is kept beside the light one; forgetting drops both.
        assert_eq!(super::cached_look(&store, "d1", &v, true), None, "no dark picture yet");
        let dark = png(4, 2);
        assert_eq!(super::take(&store, Role::Edit, "d1", "Letter.docx", &v, &dark, true).err().map(|b| b.code), None);
        assert_eq!(super::cached_look(&store, "d1", &v, true), Some(dark));
        assert_eq!(super::cached(&store, "d1", &v), Some(pic.clone()), "light picture untouched");
        // Card 266: after a newer save the old picture is still there to show (stale), until the
        // new one is sent.
        assert_eq!(super::stale_look(&store, "d1", false), Some((pic.clone(), v.clone())));
        assert_eq!(super::cached(&store, "d1", "9-9"), None, "not fresh for another version");
        super::forget(&store, "d1");
        assert_eq!(super::stale_look(&store, "d1", false), None, "nothing kept, nothing stale");
        assert_eq!((super::cached(&store, "d1", &v), super::cached_look(&store, "d1", &v, true)), (None, None));
        assert_eq!(super::png_size(&png(3, 7)), Ok((3, 7)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// THUMB_DIR=folder cargo test … draws every spreadsheet in that folder to <name>.png (by eye).
    #[test]
    fn draw_folder_for_a_look() {
        let Ok(dir) = std::env::var("THUMB_DIR") else { return };
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".xlsx") {
                let t = std::time::Instant::now();
                let png = super::from_bytes(&name, &std::fs::read(e.path()).unwrap(), &Default::default()).unwrap();
                eprintln!("{name}: {} bytes in {:?}", png.len(), t.elapsed());
                std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
            }
        }
    }
}

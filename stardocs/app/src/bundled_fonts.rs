//! Fonts we bundle as stand-ins for the fonts most documents use, on the web and on desktops
//! without them: Arimo for Arial (a new document's default, as in Google Docs), Carlito for
//! Calibri and Caladea for Cambria (Word's defaults since 2007). Each is drawn to its original's
//! widths, and WordCraft already draws a missing Arial, Calibri or Cambria in its installed metric
//! twin, so with these present the text keeps the original's widths and breaks lines where Word
//! and Google Docs do, with no warning in the font box. They are added as a document's fonts are:
//! for this run, not as user fonts.

use starbase_design::ui::character_picker::Pictures;

/// Arimo's four faces (app/fonts, Apache License 2.0), in the program: every new document uses it.
const ARIMO: [&[u8]; 4] = [
    include_bytes!("../fonts/Arimo-Regular.ttf"),
    include_bytes!("../fonts/Arimo-Bold.ttf"),
    include_bytes!("../fonts/Arimo-Italic.ttf"),
    include_bytes!("../fonts/Arimo-BoldItalic.ttf"),
];

/// Noto Emoji (app/fonts, SIL Open Font License 1.1), a monochrome emoji font: the fallback that
/// draws an emoji in the page, as egui's own copy does in the interface (the browser has no system
/// emoji font). Added as a document font, so the layout finds it when the text's font lacks the glyph.
const NOTO_EMOJI: &[u8] = include_bytes!("../fonts/NotoEmoji-Regular.ttf");

/// Whether the page can draw every character of `s`: in a loaded face or a system fallback.
pub fn body_can_draw(s: &str) -> bool {
    let db = wordcraft_fonts::FontDb::global();
    s.chars().all(|c| matches!(c, '\u{200d}' | '\u{fe0f}') || db.fallback_for(c, u32::MAX).is_some())
}

/// Carlito's and Caladea's faces (app/fonts/office, SIL Open Font License 1.1): file, family.
pub const OFFICE: [(&str, &str); 8] = [
    ("Carlito-Regular.ttf", "Carlito"),
    ("Carlito-Bold.ttf", "Carlito"),
    ("Carlito-Italic.ttf", "Carlito"),
    ("Carlito-BoldItalic.ttf", "Carlito"),
    ("Caladea-Regular.ttf", "Caladea"),
    ("Caladea-Bold.ttf", "Caladea"),
    ("Caladea-Italic.ttf", "Caladea"),
    ("Caladea-BoldItalic.ttf", "Caladea"),
];

/// The desktop program carries Carlito and Caladea inside it, in [`OFFICE`]'s order.
#[cfg(not(target_arch = "wasm32"))]
const OFFICE_BYTES: [&[u8]; 8] = [
    include_bytes!("../fonts/office/Carlito-Regular.ttf"),
    include_bytes!("../fonts/office/Carlito-Bold.ttf"),
    include_bytes!("../fonts/office/Carlito-Italic.ttf"),
    include_bytes!("../fonts/office/Carlito-BoldItalic.ttf"),
    include_bytes!("../fonts/office/Caladea-Regular.ttf"),
    include_bytes!("../fonts/office/Caladea-Bold.ttf"),
    include_bytes!("../fonts/office/Caladea-Italic.ttf"),
    include_bytes!("../fonts/office/Caladea-BoldItalic.ttf"),
];

/// Arrows, mathematical signs and shapes none of the other fonts has (app/fonts/office, made by
/// `build_symbols_font.py`; card 626), with Roboto's line height: file, family.
pub const SYMBOLS: (&str, &str) = ("StarbaseSymbols-Regular.ttf", "Starbase Symbols");
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SYMBOLS_BYTES: &[u8] = include_bytes!("../fonts/office/StarbaseSymbols-Regular.ttf");

static EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counts font additions: anything cached from what fonts are installed is read again when it changes (card 342).
pub fn epoch() -> u64 {
    EPOCH.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Groups of font files on their way ([`fetch_batch`]).
    static WAITING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// No font file is on its way: the page is in the fonts it keeps.
#[cfg(target_arch = "wasm32")]
pub fn settled() -> bool {
    WAITING.with(std::cell::Cell::get) == 0
}

/// Adds `files` (bytes, family) to the font database; `what` names them in a warning.
fn add_files(files: Vec<(Vec<u8>, String)>, what: &str) {
    EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let n = files.len();
    if wordcraft_fonts::FontDb::global().add_document_fonts(files) != n {
        log::warn!("{what} didn't load fully");
    }
}

fn named(faces: &[&[u8]], family: &str) -> Vec<(Vec<u8>, String)> {
    faces.iter().map(|b| (b.to_vec(), family.to_string())).collect()
}

/// The faces every Docs has from its first frame, in the browser too, and what a warning calls them.
pub(crate) fn at_start() -> [(Vec<(Vec<u8>, String)>, &'static str); 3] {
    use starbase_design::fonts::roboto;
    [
        (named(&[roboto::REGULAR, roboto::BOLD], starbase_design::DEFAULT_FONT), "Roboto (new documents' font)"),
        (named(&ARIMO, "Arimo"), "Arimo (the bundled stand-in for Arial)"),
        (named(&[NOTO_EMOJI], "Noto Emoji"), "Noto Emoji (the emoji fallback)"),
    ]
}

/// Adds the bundled fonts before any text is laid out. In the browser Carlito and Caladea are
/// not in the program (3.0 MB, 0.83 MB brotli: a tenth more to download): [`fetch_office`] fetches them.
pub fn add() {
    for (files, what) in at_start() {
        add_files(files, what);
    }
    // The browser fetches the italics after start ([`fetch_office`]); a desktop carries them.
    #[cfg(not(target_arch = "wasm32"))]
    add_files(named(&starbase_design::fonts::roboto::italics(), starbase_design::DEFAULT_FONT), "Roboto's italics");
    #[cfg(not(target_arch = "wasm32"))]
    add_files(
        OFFICE_BYTES.iter().zip(OFFICE).map(|(b, (_, family))| (b.to_vec(), family.to_string())).collect(),
        "Carlito and Caladea (the bundled stand-ins for Calibri and Cambria)",
    );
    // A desktop has no colour emoji font of ours to wait for.
    #[cfg(not(target_arch = "wasm32"))]
    wordcraft_fonts::FontDb::global().set_color_emoji_missing(true);
    #[cfg(not(target_arch = "wasm32"))]
    add_files(named(&[SYMBOLS_BYTES], SYMBOLS.1), "Starbase Symbols (arrows and mathematical signs)");
}

/// The browser: fetches Carlito and Caladea from beside the page (`office/`, copied there by
/// Trunk) while the document opens, and adds them once all have arrived. A document already
/// drawn in a fallback font is laid out again in them. A file that fails is logged and left out.
#[cfg(target_arch = "wasm32")]
pub fn fetch_office(ctx: egui::Context) {
    let roboto: Vec<(String, &'static str)> =
        starbase_design::fonts::roboto::ITALIC_FILES.iter().map(|f| (format!("roboto/{f}"), starbase_design::DEFAULT_FONT)).collect();
    fetch_batch(ctx.clone(), roboto, "Roboto italics (new documents' font)");
    fetch_batch(ctx.clone(), vec![(format!("office/{}", SYMBOLS.0), SYMBOLS.1)], "Starbase Symbols (arrows and mathematical signs)");
    let office = OFFICE.iter().map(|(f, family)| (format!("office/{f}"), *family)).collect();
    fetch_batch(ctx, office, "Carlito and Caladea (the bundled stand-ins for Calibri and Cambria)");
}

/// Noto Color Emoji 2.057 beside the page, under a name no document's own font has. The server lets a
/// browser keep a file for a year when its name ends in 16 digits of its fingerprint (SHA-256): a new version needs its new name.
#[cfg(any(target_arch = "wasm32", test))]
const COLOR_EMOJI: (&str, &str) = ("emoji/NotoColorEmoji-b8e25ea68db82f9e.ttf", wordcraft_fonts::OWN_COLOR_EMOJI);

/// Whether our font is among the colour emoji fonts. A document's own isn't ours: it may have a few emoji only.
#[cfg(any(target_arch = "wasm32", test))]
fn is_ours<'a>(mut families: impl Iterator<Item = &'a str>) -> bool {
    families.any(|f| f == COLOR_EMOJI.1)
}

/// Where the colour emoji font is (card 625).
#[derive(Clone, Copy, PartialEq, Debug)]
#[cfg(any(target_arch = "wasm32", test))]
pub enum EmojiFont {
    /// No text has needed it yet.
    NotAsked,
    Coming,
    Here,
    /// It couldn't be fetched, so many times; the next try is at `again` (egui's seconds).
    Missing {
        tries: i32,
        again: f64,
    },
}

#[cfg(any(target_arch = "wasm32", test))]
impl EmojiFont {
    /// Whether to fetch it now; `met`: text that was laid out had an emoji.
    pub fn due(self, met: bool, now: f64) -> bool {
        match self {
            Self::NotAsked => met,
            Self::Missing { again, .. } => now >= again,
            Self::Coming | Self::Here => false,
        }
    }

    /// After a failure at `now`: again in 5 seconds, then 10, 20 … and at last every 5 minutes.
    pub fn failed(before: i32, now: f64) -> Self {
        Self::Missing { tries: before + 1, again: now + (5.0 * 2f64.powi(before.min(6))).min(300.0) }
    }
}

#[cfg(target_arch = "wasm32")]
thread_local!(static EMOJI: std::cell::Cell<EmojiFont> = const { std::cell::Cell::new(EmojiFont::NotAsked) });

#[cfg(target_arch = "wasm32")]
pub fn emoji_font() -> EmojiFont {
    EMOJI.with(std::cell::Cell::get)
}

/// Somebody waits for the font: a failed try is made again at once.
#[cfg(target_arch = "wasm32")]
pub fn want_emoji_now() {
    if let EmojiFont::Missing { tries, .. } = emoji_font() {
        EMOJI.with(|e| e.set(EmojiFont::Missing { tries, again: 0.0 }));
    }
}

/// A desktop has no server to ask.
#[cfg(not(target_arch = "wasm32"))]
pub fn want_emoji_now() {}

/// What the character panel shows its emoji with.
#[cfg(target_arch = "wasm32")]
pub fn emoji_pictures() -> Pictures {
    pictures_of(emoji_font(), wordcraft_fonts::emoji::color_font_missing())
}

/// `failed`: the last try did not bring it.
#[cfg(any(target_arch = "wasm32", test))]
fn pictures_of(font: EmojiFont, failed: bool) -> Pictures {
    match font {
        EmojiFont::Here => Pictures::Here,
        EmojiFont::Coming if failed => Pictures::Coming,
        EmojiFont::NotAsked | EmojiFont::Coming => Pictures::Coming,
        EmojiFont::Missing { .. } => Pictures::Missing,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn emoji_pictures() -> Pictures {
    if wordcraft_fonts::FontDb::global().color_emoji().is_some() { Pictures::Here } else { Pictures::Missing }
}

/// Card 625: fetches the colour emoji font when text that was laid out had an emoji. Until it is there
/// an emoji stands in black and white or as a grey disc, in the same box; when it can't be had, in
/// black and white, and the fetch is tried again.
#[cfg(target_arch = "wasm32")]
pub fn fetch_emoji_if_met(ctx: &egui::Context) {
    let (now, was) = (ctx.input(|i| i.time), emoji_font());
    if !was.due(wordcraft_fonts::emoji::emoji_met(), now) {
        if let EmojiFont::Missing { again, .. } = was {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((again - now).clamp(0.1, 300.0)));
        }
        return;
    }
    let tries = if let EmojiFont::Missing { tries, .. } = was { tries } else { 0 };
    EMOJI.with(|e| e.set(EmojiFont::Coming));
    WAITING.with(|w| w.set(w.get() + 1));
    let ctx = ctx.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let (url, family) = COLOR_EMOJI;
        let db = wordcraft_fonts::FontDb::global();
        match crate::server::fetch("GET", url, None, None).await {
            Ok((200, _, bytes)) => add_files(vec![(bytes, family.to_string())], family),
            Ok((code, ..)) => log::warn!("{url}: error {code}"),
            Err(e) => log::warn!("{url}: {e}"),
        }
        let here = is_ours(db.color_emoji_faces().iter().map(|f| f.family.as_str()));
        db.set_color_emoji_missing(!here);
        let now = ctx.input(|i| i.time);
        EMOJI.with(|e| e.set(if here { EmojiFont::Here } else { EmojiFont::failed(tries, now) }));
        WAITING.with(|w| w.set(w.get() - 1));
        ctx.request_repaint();
    });
}

/// Fetches `files` (url, family) and adds them together once all have arrived (Roboto's italics
/// first: until then italic text draws in the regular face, then the document is laid out again).
#[cfg(target_arch = "wasm32")]
fn fetch_batch(ctx: egui::Context, files: Vec<(String, &'static str)>, what: &'static str) {
    use std::cell::RefCell;
    use std::rc::Rc;
    let got: Rc<RefCell<(usize, Vec<(Vec<u8>, String)>)>> = Rc::default();
    let n = files.len();
    if n > 0 {
        WAITING.with(|w| w.set(w.get() + 1));
    }
    for (url, family) in files {
        let (got, ctx) = (got.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            match crate::server::fetch("GET", &url, None, None).await {
                Ok((200, _, bytes)) => got.borrow_mut().1.push((bytes, family.to_string())),
                Ok((code, ..)) => log::warn!("{url}: error {code}"),
                Err(e) => log::warn!("{url}: {e}"),
            }
            let mut g = got.borrow_mut();
            g.0 += 1;
            if g.0 == n {
                WAITING.with(|w| w.set(w.get() - 1));
                if !g.1.is_empty() {
                    add_files(std::mem::take(&mut g.1), what);
                    ctx.request_repaint();
                }
            }
        });
    }
}

/// Card 283: the font menu. Word's fonts under Word's names, each drawn in a free font made to the
/// same letter widths (so a Word file keeps its line and page breaks): Word name, stand-in.
pub const WORD_FONTS: [(&str, &str); 6] = [
    ("Arial", "Arimo"),
    ("Calibri", "Carlito"),
    ("Cambria", "Caladea"),
    ("Courier New", "Cousine"),
    ("Georgia", "Gelasio"),
    ("Times New Roman", "Tinos"),
];

/// Popular Google Docs fonts, built in (fetched when a document or the menu choice needs them).
pub const GOOGLE_FONTS: [&str; 7] = ["Lato", "Merriweather", "Montserrat", "Noto Serif", "Open Sans", "Playfair Display", "Roboto Slab"];

/// The stand-in a Word font name is drawn in, if it is one of [`WORD_FONTS`].
pub fn stand_in(font: &str) -> Option<&'static str> {
    WORD_FONTS.iter().find(|(w, _)| w.eq_ignore_ascii_case(font.trim())).map(|(_, s)| *s)
}

/// Fonts that are only a stand-in or a fallback: shown by the Word name (or not at all), never as a choice.
const NOT_A_CHOICE: [&str; 10] =
    ["Arimo", "Carlito", "Caladea", "Cousine", "Gelasio", "Tinos", "Noto Emoji", "Noto Color Emoji", wordcraft_fonts::OWN_COLOR_EMOJI, SYMBOLS.1];

/// Weight words at the end of a family name: "Inter SemiBold" is Inter at one weight, not a font.
const WEIGHTS: [&str; 10] = ["Thin", "ExtraLight", "Light", "Medium", "SemiBold", "Semibold", "ExtraBold", "Black", "Heavy", "Demi"];

/// The family a face name belongs to: "Inter SemiBold" is "Inter".
pub fn family_of(name: &str) -> &str {
    for w in WEIGHTS {
        if let Some(rest) = name.strip_suffix(w)
            && let Some(base) = rest.strip_suffix(' ')
            && !base.is_empty()
        {
            return base;
        }
    }
    name
}

/// The font menu: what the engine can draw, weights folded into their family, stand-ins and the
/// emoji fallback left out, plus the Word and Google fonts by name (`built_in`: this build can fetch
/// them; the desktop program only draws the engine's own). Sorted, no repeats.
pub fn font_menu(engine: &[String], built_in: bool) -> Vec<String> {
    let mut out: Vec<String> =
        engine.iter().map(|f| family_of(f).to_string()).filter(|f| !NOT_A_CHOICE.iter().any(|n| n.eq_ignore_ascii_case(f))).collect();
    if built_in {
        out.extend(WORD_FONTS.iter().map(|(w, _)| w.to_string()));
        out.extend(GOOGLE_FONTS.iter().map(|g| g.to_string()));
    }
    out.sort_by_key(|s| s.to_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

/// The menu's top line when the document's font is not installed: its name and what draws it.
pub fn missing_line(font: &str, shown_as: &str) -> String {
    format!("{font} (not available, shown as {shown_as})")
}

/// The hover tip of a Word font in the menu: what draws it, when that is a look-alike.
pub fn tip(font: &str) -> Option<String> {
    stand_in(font).map(|s| format!("Shown with {s}, which has the same letter widths"))
}

/// The files of a font fetched on demand (`web/`): (file, family it is added as), none for a font
/// that is already in the program or fetched at start (Arial's Arimo, Calibri's Carlito, Cambria's Caladea).
#[cfg(any(target_arch = "wasm32", test))]
pub fn web_files(font: &str) -> Vec<(String, &'static str)> {
    let (stem, family, faces): (String, &'static str, &[&str]) = if let Some(s) = stand_in(font) {
        match s {
            "Arimo" | "Carlito" | "Caladea" => return Vec::new(),
            // Georgia is drawn in Gelasio's files added as "Georgia": the engine has no twin for it.
            "Gelasio" => ("Gelasio".into(), "Georgia", &["Regular", "Bold", "Italic", "BoldItalic"]),
            "Tinos" => ("Tinos".into(), "Tinos", &["Regular", "Bold", "Italic", "BoldItalic"]),
            _ => ("Cousine".into(), "Cousine", &["Regular", "Bold", "Italic", "BoldItalic"]),
        }
    } else if let Some(g) = GOOGLE_FONTS.iter().find(|g| g.eq_ignore_ascii_case(font.trim())) {
        let faces: &[&str] = if *g == "Roboto Slab" { &["Regular", "Bold"] } else { &["Regular", "Bold", "Italic", "BoldItalic"] };
        (g.replace(' ', ""), g, faces)
    } else {
        return Vec::new();
    };
    faces.iter().map(|f| (format!("web/{stem}-{f}.ttf"), family)).collect()
}

/// The browser: starts fetching the files of `font` once (a menu choice, or a document that uses it);
/// they are added together when all have arrived, and the document is laid out again in them.
#[cfg(target_arch = "wasm32")]
pub fn ensure(ctx: &egui::Context, font: &str) {
    use std::cell::RefCell;
    use std::collections::HashSet;
    thread_local! { static ASKED: RefCell<HashSet<String>> = RefCell::default(); }
    let files = web_files(font);
    if files.is_empty() || !ASKED.with(|a| a.borrow_mut().insert(files[0].1.to_string())) {
        return;
    }
    let what: &'static str = "a bundled font fetched on demand";
    fetch_batch(ctx.clone(), files, what);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ensure(_ctx: &egui::Context, _font: &str) {}

#[cfg(test)]
mod menu_tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_menu_has_word_and_google_fonts_and_no_weights() {
        let engine = names(&[
            "Arimo",
            "Inter",
            "Inter Medium",
            "Inter SemiBold",
            "JetBrains Mono",
            "Noto Emoji",
            "Noto Color Emoji",
            "Roboto",
            "Source Serif 4",
            "Source Serif 4 Semibold",
            "Carlito",
        ]);
        let m = font_menu(&engine, true);
        for want in [
            "Calibri",
            "Times New Roman",
            "Arial",
            "Cambria",
            "Courier New",
            "Georgia",
            "Lato",
            "Open Sans",
            "Merriweather",
            "Montserrat",
            "Roboto Slab",
            "Playfair Display",
            "Noto Serif",
            "Inter",
            "Roboto",
        ] {
            assert!(m.iter().any(|f| f == want), "{want} missing from {m:?}");
        }
        for gone in ["Noto Emoji", "Noto Color Emoji", "Inter Medium", "Inter SemiBold", "Source Serif 4 Semibold", "Carlito", "Arimo"] {
            assert!(!m.iter().any(|f| f == gone), "{gone} should not be a choice: {m:?}");
        }
        assert_eq!(m.iter().filter(|f| *f == "Inter").count(), 1);
        assert_eq!(font_menu(&engine, false).iter().filter(|f| *f == "Calibri").count(), 0, "the desktop lists only the engine's own");
    }

    #[test]
    fn a_failed_emoji_font_is_tried_again_less_and_less_often() {
        assert!(!EmojiFont::NotAsked.due(false, 9.0) && EmojiFont::NotAsked.due(true, 9.0));
        assert!(!EmojiFont::Coming.due(true, 9.0) && !EmojiFont::Here.due(true, 9.0));
        let first = EmojiFont::failed(0, 100.0);
        assert_eq!(first, EmojiFont::Missing { tries: 1, again: 105.0 });
        assert!(!first.due(true, 104.9) && first.due(true, 105.0));
        assert_eq!(EmojiFont::failed(1, 100.0), EmojiFont::Missing { tries: 2, again: 110.0 });
        assert_eq!(EmojiFont::failed(400, 100.0), EmojiFont::Missing { tries: 401, again: 400.0 });
    }

    #[test]
    fn a_fetch_after_a_failed_one_is_told_from_the_first() {
        let missing = EmojiFont::failed(0, 1.0);
        let all = [(EmojiFont::NotAsked, false), (EmojiFont::Coming, false), (missing, true), (EmojiFont::Coming, true), (EmojiFont::Here, false)];
        let want = [Pictures::Coming, Pictures::Coming, Pictures::Missing, Pictures::Again, Pictures::Here];
        assert_eq!(all.map(|(font, failed)| pictures_of(font, failed)), want);
    }

    #[test]
    fn a_documents_own_emoji_font_is_not_ours_and_ours_is_no_choice() {
        assert!(!is_ours(["Segoe UI Emoji", "Noto Color Emoji"].into_iter()) && is_ours(["Segoe UI Emoji", COLOR_EMOJI.1].into_iter()));
        assert!(NOT_A_CHOICE.contains(&COLOR_EMOJI.1));
    }

    /// A browser keeps the file for a year by its name, so another file needs another name (card 625).
    #[test]
    fn the_colour_emoji_font_is_named_after_its_fingerprint() {
        use sha2::Digest;
        let path = format!("{}/fonts/{}", env!("CARGO_MANIFEST_DIR"), COLOR_EMOJI.0);
        let sum = sha2::Sha256::digest(std::fs::read(path).unwrap());
        let start: String = sum.iter().take(8).map(|b| format!("{b:02x}")).collect();
        assert_eq!(COLOR_EMOJI.0, format!("emoji/NotoColorEmoji-{start}.ttf"));
    }

    #[test]
    fn word_fonts_name_their_look_alike() {
        assert_eq!(tip("Calibri").unwrap(), "Shown with Carlito, which has the same letter widths");
        assert_eq!(stand_in("times new roman"), Some("Tinos"));
        assert!(tip("Lato").is_none());
        assert_eq!(missing_line("Zapf", "Roboto"), "Zapf (not available, shown as Roboto)");
        assert_eq!(family_of("Medium"), "Medium");
        assert_eq!(family_of("Inter SemiBold"), "Inter");
    }

    #[test]
    fn every_font_file_exists_and_carries_a_licence() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        for f in WORD_FONTS.iter().map(|(w, _)| *w).chain(GOOGLE_FONTS) {
            for (file, _) in web_files(f) {
                let len = std::fs::metadata(dir.join(&file)).unwrap_or_else(|e| panic!("{file}: {e}")).len();
                assert!(len > 10_000, "{file} is {len} bytes");
            }
        }
        let n =
            std::fs::read_dir(dir.join("web")).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("LICENSE")).count();
        assert!(n >= 9, "licences shipped: {n}");
    }
}

//! The font every new spreadsheet, document and presentation starts in ([`DEFAULT_FONT`]), and the
//! one copy of its files (`starsheets/crates/design/roboto`, SIL Open Font License 1.1, `OFL.txt`
//! beside them). Changing the default for all three apps is a change to [`DEFAULT_FONT`] alone.
//!
//! The faces are statics: an app links only the ones it names, so a face no code uses adds nothing
//! to that app's download (the header uses Regular everywhere; Docs and Slides add Bold, Sheets all).

/// The font new blank files start in, in Sheets, Docs and Slides (James 2026-11-30: one common default).
/// Existing files and templates keep their own fonts.
pub const DEFAULT_FONT: &str = "Roboto";

/// Roboto's faces (v3.016, unmodified; `roboto/README.md`).
pub mod roboto {
    pub static REGULAR: &[u8] = include_bytes!("../roboto/Roboto-Regular.ttf");
    pub static MEDIUM: &[u8] = include_bytes!("../roboto/Roboto-Medium.ttf");
    pub static BOLD: &[u8] = include_bytes!("../roboto/Roboto-Bold.ttf");
    pub static ITALIC: &[u8] = include_bytes!("../roboto/Roboto-Italic.ttf");
    pub static BOLD_ITALIC: &[u8] = include_bytes!("../roboto/Roboto-BoldItalic.ttf");
    /// The italic faces a web build fetches after start instead of carrying them (Docs, Slides):
    /// file names inside the `roboto/` folder Trunk copies beside the page, in [`italics`]' order.
    pub const ITALIC_FILES: [&str; 2] = ["Roboto-Italic.ttf", "Roboto-BoldItalic.ttf"];
    /// [`ITALIC_FILES`]' bytes, for desktop builds (they carry everything).
    pub fn italics() -> [&'static [u8]; 2] {
        [ITALIC, BOLD_ITALIC]
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_face_is_a_font_with_its_licence_beside_it() {
        use super::roboto::*;
        for f in [REGULAR, MEDIUM, BOLD, ITALIC, BOLD_ITALIC] {
            assert!(f.len() > 100_000 && f[..4] == [0, 1, 0, 0], "a TrueType file");
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("roboto");
        assert!(dir.join("OFL.txt").is_file(), "the licence sits beside the shipped copy");
        assert!(ITALIC_FILES.iter().all(|f| dir.join(f).is_file()));
    }
}

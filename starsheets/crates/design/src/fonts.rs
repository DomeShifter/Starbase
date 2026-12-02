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

/// Adds the design crate's own named faces to `defs`: the header face ([`crate::header::FAMILY`],
/// Roboto Regular) and the bold UI face ([`crate::header::BOLD_FAMILY`], Roboto Medium). An app (or a
/// test harness) that calls `ctx.set_fonts` passes its definitions through this before the first frame,
/// so the shared header and switcher never paint a family egui has not bound yet; without it the
/// header registers them itself one pass late (plain font for that pass).
#[cfg(feature = "egui")]
pub fn add_shared_faces(defs: &mut egui::FontDefinitions) {
    for (name, face) in [(crate::header::FAMILY, roboto::REGULAR), (crate::header::BOLD_FAMILY, roboto::MEDIUM)] {
        defs.font_data.insert(name.into(), std::sync::Arc::new(egui::FontData::from_static(face)));
        defs.families.insert(egui::FontFamily::Name(name.into()), vec![name.into()]);
    }
}

/// `egui`'s default fonts plus [`add_shared_faces`], installed on `ctx` (call before the first frame).
#[cfg(feature = "egui")]
pub fn install_shared_faces(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    add_shared_faces(&mut defs);
    ctx.set_fonts(defs);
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

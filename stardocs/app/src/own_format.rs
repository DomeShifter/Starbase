//! The open file keeps its own format: what a save may bring into it, for both links (server.rs and
//! localfile.rs). A Word file that is given OpenDocument bytes, or the other way round, no longer
//! opens as what its name says, and every later save goes on from there (card 540).

use starbase_templates::kinds::is_open_document;

/// Whether a saved file is the document itself (a Word or OpenDocument package) rather than an
/// export.
pub fn is_document(name: &str) -> bool {
    matches!(ending(name).as_str(), "docx" | "docm" | "dotx" | "dotm" | "odt")
}

fn ending(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase())
}

/// Why `bytes`, saved as `name`, may not go into the file `open` (empty: a new document without a
/// file yet). `moves`: the engine takes the document to be `name` from then on, so a format that is
/// no document of ours would take every later save away from the open file.
pub fn refused(open: &str, name: &str, bytes: &[u8], moves: bool) -> Option<String> {
    let document = is_document(name);
    let other = if document {
        // A .doc or .rtf is saved as a new .docx beside it, so only our own formats are compared.
        (is_document(open) && ending(open) != ending(name)) || is_open_document(bytes) != (ending(name) == "odt")
    } else {
        moves
    };
    let shown = if open.is_empty() { "This document" } else { open };
    other.then(|| format!("{shown} can't be saved as another kind of file, so nothing was saved. For a copy, use File > Download."))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORD: &[u8] = b"PK\x03\x04 a Word file";
    /// A password-protected Word file is no zip.
    const LOCKED: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";

    fn odt() -> Vec<u8> {
        let doc = wordcraft_engine::blank_document(&Default::default());
        wordcraft_engine::io::save_bytes_with("a.odt", &doc, None, &Default::default()).unwrap_or_default()
    }

    #[test]
    fn a_file_only_takes_its_own_format() {
        let odt = odt();
        for (open, name, bytes, moves, stops) in [
            ("A.docx", "A.docx", WORD, false, false),
            ("A.DOCX", "Other name.docx", WORD, true, false),
            ("A.docx", "A.docx", LOCKED, false, false),
            ("A.odt", "A.odt", &odt, false, false),
            ("", "Document1.docx", WORD, true, false),
            ("Old.rtf", "Old.docx", WORD, true, false),
            // An export is a download, not a save.
            ("A.docx", "A.pdf", b"%PDF-", false, false),
            ("A.docx", "A.odt", &odt, true, true),
            ("A.docx", "A.docx", &odt, false, true),
            ("A.odt", "A.docx", WORD, true, true),
            ("A.odt", "A.odt", WORD, false, true),
            ("A.docx", "A.dotx", WORD, true, true),
            ("A.docx", "A.rtf", b"{\\rtf", true, true),
            ("", "Document1.docx", &odt, true, true),
        ] {
            assert_eq!(refused(open, name, bytes, moves).is_some(), stops, "{open} <- {name}, {moves}");
        }
    }

    /// Card 690: every OpenDocument file we save says so, also one opened from a LibreOffice file. The
    /// server reads it there: what doesn't say so is from outside, and is kept as it came.
    #[test]
    fn every_saved_odt_says_who_wrote_it() {
        use std::io::{Cursor, Read, Write};
        use wordcraft_engine::io::{open_bytes, save_bytes};
        const OURS: &str = "<meta:generator>WordCraft</meta:generator>";
        const THEIRS: &str = "<meta:generator>LibreOffice/24.8.4.2$Linux_X86_64 LibreOffice_project/480</meta:generator>";
        let parts = |file: &[u8]| -> Vec<(String, Vec<u8>)> {
            let mut zip = zip::ZipArchive::new(Cursor::new(file)).unwrap();
            let count = zip.len();
            let read = |i| {
                let mut part = zip.by_index(i).unwrap();
                let mut bytes = Vec::new();
                part.read_to_end(&mut bytes).unwrap();
                (part.name().to_string(), bytes)
            };
            (0..count).map(read).collect()
        };
        let said = |file: &[u8]| String::from_utf8(parts(file).into_iter().find(|(name, _)| name == "meta.xml").unwrap().1).unwrap();
        let new = odt();
        assert!(said(&new).contains(OURS), "{}", said(&new));
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in parts(&new) {
            zip.start_file(&*name, zip::write::SimpleFileOptions::default()).unwrap();
            let bytes = if name == "meta.xml" { said(&new).replace(OURS, THEIRS).into_bytes() } else { bytes };
            zip.write_all(&bytes).unwrap();
        }
        let from = zip.finish().unwrap().into_inner();
        assert!(said(&from).contains(THEIRS));
        let again = said(&save_bytes("a.odt", &open_bytes("a.odt", &from).unwrap()).unwrap());
        assert!(again.contains(OURS) && !again.contains("LibreOffice"), "{again}");
    }
}

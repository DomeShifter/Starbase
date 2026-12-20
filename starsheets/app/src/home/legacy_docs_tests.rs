//! Card 340 slice 2c: Drive opens a `.doc` or `.rtf` in Docs (an editor, the Docs logo, a
//! "document" in the Type filter), the way it opens a `.docx`.
use super::items::{Opens, file_kind, kind_icon, opens_as};

#[test]
fn a_doc_or_rtf_file_opens_in_docs_like_a_docx() {
    for name in ["Old.doc", "Old.DOC", "Letter.rtf", "Letter.RTF", "Letter.docx"] {
        assert_eq!(file_kind(name), "doc", "{name}");
        assert_eq!(opens_as(name), Opens::Editor, "{name}");
        assert_eq!(kind_icon(name), "stardocs", "{name}");
    }
}

#[test]
fn files_that_only_look_like_them_are_not_documents() {
    for name in ["notes.docs", "Old.doc.bak", "rtf", "a.rtf.zip", "x.dot"] {
        assert_ne!(file_kind(name), "doc", "{name}");
    }
}

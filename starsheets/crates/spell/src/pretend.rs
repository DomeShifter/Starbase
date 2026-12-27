//! Languages that don't exist, for tests only (feature `pretend`, never in a program): they show that a
//! new row in the table reaches every place. "Qixish" has what English has not: compounds, letters
//! against the front of a word, files in an old encoding and a name written from right to left.

use crate::languages::{Encoding, Language, Reader, Row};
use std::cell::Cell;

#[cfg(target_arch = "wasm32")]
compile_error!("the pretend languages are for tests, never for the apps");

thread_local! {
    static TABLE: Cell<Option<&'static [Language]>> = const { Cell::new(None) };
}

pub(crate) fn table() -> Option<&'static [Language]> {
    TABLE.get()
}

/// `SET ISO8859-1`; `straße`, `haus`, `tür` may be joined; 0xDF is ß, 0xFC is ü.
const AFF: &[u8] = b"SET ISO8859-1\nCOMPOUNDFLAG Z\nCOMPOUNDMIN 3\n";
const DIC: &[u8] = b"5\nhaus/Z\nt\xFCr/Z\nstra\xDFe/Z\nund\n\xE9cole\n";

const QIXISH: Row = Row {
    code: "qx-QX",
    also: &["qx"],
    label: "Qixish",
    name: "Qixish (\u{5e7}\u{5d9}\u{5e7}\u{5e1})",
    short: "Qixish",
    dir: "qx",
    encoding: Encoding::Latin1,
    reader: Reader::General,
    extra: &["emoji\n"],
    endings: &[("en", "")],
    before: &["l'"],
    after: &[],
    grammar: None,
    grammar_spelling: &[],
    synonyms: None,
    deck_tags: &["qx", "qx-qx"],
    #[cfg(any(test, feature = "embed"))]
    files: (AFF, DIC),
};

/// Its two files, as the server would send them.
pub const FILES: (&[u8], &[u8]) = (AFF, DIC);

/// Runs `f` with the real languages plus pretend ones, `count` in all, on this thread.
pub fn with<R>(count: usize, f: impl FnOnce() -> R) -> R {
    struct Back(Option<&'static [Language]>);
    impl Drop for Back {
        fn drop(&mut self) {
            TABLE.set(self.0);
        }
    }
    let _back = Back(TABLE.get());
    set(count);
    f()
}

/// [`with`] until the thread ends: for a test that is a whole window.
pub fn set(count: usize) {
    TABLE.set(None);
    let mut all = Language::all().to_vec();
    for i in all.len()..count {
        all.push(Language::of(Box::leak(Box::new(if i == 2 { QIXISH } else { other(i + 1) }))));
    }
    TABLE.set(Some(all.leak()));
}

fn other(i: usize) -> Row {
    let word = |s: String| -> &'static str { s.leak() };
    let short = word(format!("Pretend {i}"));
    // `qaa` to `qtz` are kept free for private use.
    let code = word(format!("qa{}", (b'a' + i as u8) as char));
    let deck_tags = vec![code].leak();
    Row { code, also: &[], label: short, name: short, short, dir: code, deck_tags, ..QIXISH }
}

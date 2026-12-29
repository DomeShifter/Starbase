//! The texts kept between searches: compressed, and at most [`MAX`] bytes of them in all.

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::sync::{Arc, LazyLock, Mutex};

use flate2::{Compress, Compression, FlushCompress, Status};

/// file id → path, as `Store::index` gives it.
type Index = BTreeMap<String, String>;

/// The most memory the kept texts take. Compressed, a text is about 40% of its size.
const MAX: usize = 128 * 1024 * 1024;
/// What an entry takes beside its text, about: its id, its stamp and its place in the map.
const ENTRY: usize = 160;

/// A file as it was when it was read: modified (seconds, nanoseconds) and size.
pub(super) type Stamp = (i64, i64, u64);

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(|| Mutex::new(Kept { texts: HashMap::new(), bytes: 0, max: MAX }));

/// file id → its text. A full one keeps what it has: emptied, every search of a library that doesn't fit
/// would read all of it again.
struct Kept {
    texts: HashMap<String, (Stamp, Arc<[u8]>)>,
    bytes: usize,
    max: usize,
}

/// The kept text of file `id`, if the file still is as it was then.
pub(super) fn get(id: &str, stamp: Stamp) -> Option<String> {
    let packed = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(id, stamp)?;
    let mut text = String::new();
    flate2::read::DeflateDecoder::new(&packed[..]).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Keeps a text while there is room. `index`: the files there are, asked for when it is full; `swept`: this
/// search has done that already.
pub(super) fn put(id: &str, stamp: Stamp, text: &str, swept: &mut bool, index: impl FnOnce() -> Arc<Index>) {
    if let Some(packed) = squeeze(text.as_bytes()) {
        KEPT.lock().unwrap_or_else(|e| e.into_inner()).put(id, stamp, packed.into(), swept, index);
    }
}

fn squeeze(bytes: &[u8]) -> Option<Vec<u8>> {
    /// One for all: it takes some 300 KB, much to ask for again at each small text.
    static ONE: LazyLock<Mutex<Compress>> = LazyLock::new(|| Mutex::new(Compress::new(Compression::fast(), false)));
    let mut one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    one.reset();
    let mut out = Vec::with_capacity(bytes.len() / 2 + 64);
    loop {
        let from = one.total_in() as usize;
        if one.compress_vec(&bytes[from..], &mut out, FlushCompress::Finish).ok()? == Status::StreamEnd {
            return Some(out);
        }
        out.reserve(out.capacity());
    }
}

fn size(id: &str, packed: &[u8]) -> usize {
    ENTRY + id.len() + packed.len()
}

impl Kept {
    fn get(&self, id: &str, stamp: Stamp) -> Option<Arc<[u8]>> {
        self.texts.get(id).filter(|(s, _)| *s == stamp).map(|(_, packed)| packed.clone())
    }

    fn put(&mut self, id: &str, stamp: Stamp, packed: Arc<[u8]>, swept: &mut bool, index: impl FnOnce() -> Arc<Index>) {
        if let Some((_, old)) = self.texts.remove(id) {
            self.bytes -= size(id, &old);
        }
        let more = size(id, &packed);
        if self.bytes + more > self.max && !std::mem::replace(swept, true) {
            let index = index();
            self.texts.retain(|id, _| index.contains_key(id));
            self.bytes = self.texts.iter().map(|(id, (_, packed))| size(id, packed)).sum();
        }
        if self.bytes + more <= self.max {
            self.bytes += more;
            self.texts.insert(id.to_string(), (stamp, packed));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Stamp = (1, 0, 3);

    fn put(k: &mut Kept, id: &str, swept: &mut bool, there: &[&str]) {
        let index: Index = there.iter().map(|id| (id.to_string(), String::new())).collect();
        k.put(id, AT, vec![0; 100].into(), swept, || Arc::new(index));
    }

    fn has(k: &Kept) -> Vec<&str> {
        let mut ids: Vec<&str> = k.texts.keys().map(String::as_str).collect();
        ids.sort();
        ids
    }

    #[test]
    fn a_full_one_keeps_what_it_has_and_lets_go_of_files_that_are_gone() {
        let mut k = Kept { texts: HashMap::new(), bytes: 0, max: 3 * size("a", &[0; 100]) };
        for id in ["a", "b", "c"] {
            put(&mut k, id, &mut false, &[]);
        }
        assert_eq!(has(&k), ["a", "b", "c"], "nothing goes while there is room");
        put(&mut k, "d", &mut false, &["a", "b", "c", "d"]);
        assert_eq!(has(&k), ["a", "b", "c"], "all still there: the new one is not kept");
        put(&mut k, "d", &mut true, &["a", "c", "d"]);
        assert_eq!(has(&k), ["a", "b", "c"], "looked at the files once in this search already");
        put(&mut k, "d", &mut false, &["a", "c", "d"]);
        assert_eq!(has(&k), ["a", "c", "d"], "b is gone");
        put(&mut k, "a", &mut false, &["a", "c", "d"]);
        assert_eq!((has(&k), k.bytes), (vec!["a", "c", "d"], k.max), "saved again: counted once");
    }

    #[test]
    fn every_text_comes_back_as_it_was() {
        let mut x = 7u32;
        let mut mixed = |n: usize| -> String {
            (0..n)
                .map(|_| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    char::from_u32(0x4E00 + (x >> 18)).unwrap_or('?')
                })
                .collect()
        };
        for text in [String::new(), "a".into(), "kangaroo ".repeat(50_000), mixed(10), mixed(3_000), mixed(170_000)] {
            super::put("kept-tests-2", AT, &text, &mut false, Default::default);
            assert!(super::get("kept-tests-2", AT).as_deref() == Some(&text), "{} bytes", text.len());
        }
    }

    #[test]
    fn only_the_text_of_the_file_as_it_is_now() {
        super::put("kept-tests-1", AT, "Grüße, a kangaroo", &mut false, Default::default);
        assert_eq!(super::get("kept-tests-1", AT).as_deref(), Some("Grüße, a kangaroo"));
        for other in [(2, 0, 3), (1, 1, 3), (1, 0, 4)] {
            assert_eq!(super::get("kept-tests-1", other), None);
        }
    }
}

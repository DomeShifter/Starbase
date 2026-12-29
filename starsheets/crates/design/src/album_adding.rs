//! Adding pictures to a Photos album: how many one holds, and the words for the ones that didn't go in. The server
//! says them for one request; the app for a big choice, which it sends in several.

/// The most pictures an album holds, and the most one request may name.
pub const MOST: usize = 20_000;

/// The answer to a request that names more than [`MOST`].
pub const TOO_MANY: &str = "That's too many pictures in one go: at most 20,000.";

/// Why a picture wasn't added: its name in the server's answer, and the reason for one and for several. In the
/// order they are said.
const CAUSES: [(&str, &str, &str); 5] = [
    ("away", "it can't be opened here now", "they can't be opened here now"),
    ("drive", "it is in a shared drive, and those can't be in an album", "they are in a shared drive, and those can't be in an album"),
    ("view_only", "you need \"Can edit\" for it", "you need \"Can edit\" for them"),
    ("not_in_photos", "its folder isn't in your Photos", "their folders aren't in your Photos"),
    ("full", "an album holds at most 20,000 pictures, and this one is full", "an album holds at most 20,000 pictures, and this one is full"),
];

/// One sentence for each cause there is, or None when all went in. `n`: how many were left out for the cause of
/// that name.
pub fn left_words(n: impl Fn(&str) -> u64) -> Option<String> {
    let say = |(cause, one, more): (&str, &str, &str)| match n(cause) {
        0 => None,
        1 => Some(format!("1 picture wasn't added: {one}.")),
        n => Some(format!("{n} pictures weren't added: {more}.")),
    };
    let words: Vec<String> = CAUSES.into_iter().filter_map(say).collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_say_the_number_that_holds() {
        assert_eq!(MOST, 20_000);
        assert!(TOO_MANY.contains("20,000"));
        let full = left_words(|c| if c == "full" { 2 } else { 0 }).unwrap();
        assert_eq!(full, "2 pictures weren't added: an album holds at most 20,000 pictures, and this one is full.");
        assert_eq!(left_words(|_| 0), None);
    }
}

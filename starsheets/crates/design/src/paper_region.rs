//! Letter or A4 for this person, when neither the file nor they have chosen (card 648); no egui.
//! As the units (card 627): in an English browser the account's English decides, else the
//! browser's region.

use crate::units::follows_english;

/// Where people print on Letter.
const LETTER: [&str; 14] = ["BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE"];

/// Whether paper starts as Letter. `browser`: the browser's language ("de-DE"); `english`: the
/// English on the account ("en-GB").
pub fn letter(browser: &str, english: &str) -> bool {
    if follows_english(browser) {
        return english.eq_ignore_ascii_case("en-US");
    }
    let tag = browser.split(['.', '@']).next().unwrap_or_default();
    // The region is the first part of two letters after the language ("zh-Hant-TW").
    let region = tag.split(['-', '_']).skip(1).find(|p| p.len() == 2);
    region.is_some_and(|r| LETTER.iter().any(|l| l.eq_ignore_ascii_case(r)))
}

/// [`letter`] for the person on this page.
pub fn letter_here() -> bool {
    #[cfg(target_arch = "wasm32")]
    let browser = web_sys::window().and_then(|w| w.navigator().language()).unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    let browser = String::new();
    letter(&browser, &crate::settings_view::spell_parts(crate::settings_view::spell_text().as_deref()).1)
}

#[cfg(test)]
mod tests {
    use super::letter;

    #[test]
    fn the_accounts_english_or_the_region_decides() {
        for (browser, english, want) in [
            ("en-US", "en-GB", false),
            ("en-GB", "en-US", true),
            ("", "en-GB", false),
            ("es-MX", "en-GB", true),
            ("es_ES", "en-US", false),
            ("fr-CA", "en-GB", true),
            ("zh-Hant-TW", "en-US", false),
            ("de", "en-US", false),
        ] {
            assert_eq!(letter(browser, english), want, "{browser} {english}");
        }
    }
}

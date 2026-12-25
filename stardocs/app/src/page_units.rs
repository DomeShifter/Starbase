//! Card 631 (0c): the paper of a new page and the unit lengths are shown in follow the account's English,
//! not the browser's: British is A4 and centimetres, American is Letter and inches. A browser in another
//! language keeps its own, and so does the decimal sign. A choice in the person's own settings
//! (`Prefs::region`, `Prefs::units`) wins, as before. Documents that exist do not change.

use wordcraft_engine::Region;
use wordcraft_ui_egui::WordApp;

/// The browser's region with the account's paper and unit, when the browser is in English (or says nothing).
pub fn region(browser: &Region, english: &str) -> Region {
    let mut r = browser.clone();
    if r.language.is_empty() || r.language == "en" {
        let american = english.eq_ignore_ascii_case("en-US");
        (r.letter, r.inches) = (Some(american), Some(american));
    }
    r
}

/// The account's English on its way to the document's region.
pub struct PageUnits {
    browser: Region,
    waiting: Option<String>,
}

impl PageUnits {
    pub fn new(browser: Region) -> Self {
        Self { browser, waiting: None }
    }

    /// The account's English is `english` now.
    pub fn say(&mut self, english: &str) {
        self.waiting = Some(english.to_owned());
    }

    /// Once a frame. While a window with lengths may be open (`busy`) it waits: "1.00" typed as
    /// inches must not become a centimetre under somebody's hands.
    pub fn frame(&mut self, app: &mut WordApp, busy: bool) {
        if !busy && let Some(english) = self.waiting.take() {
            app.session.system_region = region(&self.browser, &english);
        }
    }
}

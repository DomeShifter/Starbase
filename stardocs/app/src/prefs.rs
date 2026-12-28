//! Preferences between visits (#2132): the same [`UiState`] the desktop app keeps in `ui.json`
//! (theme, interface size, recent symbols, editing options…), kept in the browser's
//! `localStorage` under [`KEY`]. Restored at startup; written back whenever it changes, so a
//! reload or a closed tab keeps the last setting (browsers don't reliably run exit code).

use wordcraft_ui_egui::{UiState, WordApp, i18n, theme};

/// The `localStorage` key.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const KEY: &str = "wordcraft.ui";
/// Largest stored value read back (`localStorage` holds about 5 MB per site).
const MAX_STORED: usize = 4 << 20;

/// Apply preferences stored on an earlier visit. Missing, oversized or unreadable values leave
/// the defaults.
pub fn restore(app: &mut WordApp, stored: Option<&str>) {
    if let Some(s) = stored.filter(|s| s.len() <= MAX_STORED)
        && let Some(mut ui) = UiState::from_json(s.as_bytes())
    {
        // A chosen size keeps the engine from bringing back one under its older name (`interfaceSize`).
        ui.interface_size = theme::InterfaceSize::from_percent(100.0).unwrap_or_default();
        ui.dark_page = false;
        app.apply_prefs(ui);
        without_a_switch(app);
    }
}

/// In the browser the own words carry the account they belong to (`words.rs`), and these preferences
/// carry none. An earlier version kept a copy of the words in them: they go to
/// `word_sync::set_aside`. Gives what is left to [`restore`], and the words that could not be kept
/// there: those stay in the preferences ([`PrefsSync::without_words`]) until the next visit.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn move_words(stored: &str, shelf: &dyn starbase_spell::word_sync::Shelf) -> (String, Vec<String>) {
    let (words, rest) = take_words(stored);
    let kept = starbase_spell::word_sync::set_aside(&words, shelf);
    (rest, if kept { Vec::new() } else { words })
}

fn take_words(stored: &str) -> (Vec<String>, String) {
    let Ok(mut all) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(stored) else {
        return (Vec::new(), stored.to_string());
    };
    let words = all.remove("dictionary").and_then(|w| serde_json::from_value(w).ok()).unwrap_or_default();
    (words, serde_json::Value::Object(all).to_string())
}

/// Card 540: the only switch of these was on the engine's Options page, which our program doesn't
/// have. A choice kept from before starts as usual again, or nobody could change it back: overtype,
/// for one, eats the text after the caret in every document.
fn without_a_switch(app: &mut WordApp) {
    let usual = wordcraft_engine::Prefs::default();
    let kept = &mut app.session.prefs;
    kept.overtype = usual.overtype;
    kept.insert_key_overtype = usual.insert_key_overtype;
    kept.typing_replaces_selection = usual.typing_replaces_selection;
    kept.paper_color = usual.paper_color;
    // Card 648: its tick is for the Print page it stands on, not for every PDF from then on.
    kept.print_markup = usual.print_markup;
    // Card 627: the unit is on the account; one kept here would win over it without a word.
    kept.units = usual.units;
    // So is what is corrected while typing; only the own abbreviations are still kept here.
    kept.autocorrect = crate::corrections::only_own(&kept.autocorrect);
    app.ui.interface_size = theme::InterfaceSize::AUTO;
    app.ui.language = i18n::AUTO.into();
}

/// Tracks what was last written, so the store is written only when a preference changed.
#[derive(Default)]
pub struct PrefsSync {
    last: Option<String>,
    /// A host page's name for the user (`?author=`) and the user's own, which is stored in its
    /// place while the user keeps the host's.
    host_author: Option<(String, String)>,
    /// The own words are kept elsewhere. Only the ones in here could not be moved there, and stay.
    words_left: Option<Vec<String>>,
}

impl PrefsSync {
    /// Starts from what is already stored, so restoring doesn't write it straight back.
    pub fn new(stored: Option<String>) -> Self {
        Self { last: stored, ..Self::default() }
    }

    /// For the browser, where the own words are the account's. `left` = what [`move_words`] could not move.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn without_words(self, left: Vec<String>) -> Self {
        Self { words_left: Some(left), ..self }
    }

    /// The session signs with `host`, a host page's name for the user, but `own` stays the
    /// stored name. A name the user then chooses in File › Options is stored as usual.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn keep_own_author(&mut self, host: &str, own: &str) {
        if host != own {
            self.host_author = Some((host.to_string(), own.to_string()));
        }
    }

    /// The JSON to store when the app's preferences differ from what was last written.
    pub fn changed(&mut self, app: &WordApp) -> Option<String> {
        let mut prefs = app.prefs();
        if let Some(left) = &self.words_left {
            prefs.dictionary = left.clone();
        }
        // The colour of the pages is on the account (card 638): no second copy here.
        prefs.dark_page = false;
        // So is the unit (card 627).
        prefs.editing.units = None;
        prefs.editing.autocorrect = crate::corrections::only_own(&prefs.editing.autocorrect);
        if let Some((host, own)) = &self.host_author
            && prefs.author.as_deref() == Some(host.as_str())
        {
            prefs.author = Some(own.clone());
        }
        let json = match serde_json::to_string(&prefs) {
            Ok(j) => j,
            Err(e) => {
                log::warn!("preferences: cannot serialize: {e}");
                return None;
            }
        };
        if self.last.as_deref() == Some(json.as_str()) {
            return None;
        }
        self.last = Some(json.clone());
        Some(json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wordcraft_ui_egui::Services;
    use wordcraft_ui_egui::theme::InterfaceSize;

    fn app() -> WordApp {
        WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::sample::sample_document()), Services::default())
    }

    /// A host page's name for the user signs the visit but isn't stored; a name the user then
    /// chooses is.
    #[test]
    fn host_author_is_not_stored() {
        let mut a = app();
        a.session.author = "Grace Hopper".into();
        let mut sync = PrefsSync::new(None);
        let stored = sync.changed(&a).unwrap();
        a.session.author = "rob".into();
        sync.keep_own_author("rob", "Grace Hopper");
        a.run("ui.theme", json!({"value": "dark"})).unwrap();
        let json = sync.changed(&a).expect("the theme changed");
        assert_ne!(json, stored);
        let mut next = app();
        restore(&mut next, Some(&json));
        assert_eq!(next.session.author, "Grace Hopper");
        a.session.author = "Rob Hones".into();
        let json = sync.changed(&a).expect("the user chose a name");
        let mut next = app();
        restore(&mut next, Some(&json));
        assert_eq!(next.session.author, "Rob Hones");
    }

    /// #2132: dark mode chosen on one visit is there after a reload.
    #[test]
    fn dark_mode_survives_reload() {
        let mut first = app();
        let mut sync = PrefsSync::new(None);
        let initial = sync.changed(&first);
        assert!(initial.is_some(), "first frame stores the preferences");
        assert_eq!(sync.changed(&first), None, "unchanged preferences are not rewritten");
        first.run("ui.theme", json!({"value": "dark"})).unwrap();
        let stored = sync.changed(&first).expect("the theme change is stored");

        let mut reloaded = app();
        restore(&mut reloaded, Some(&stored));
        assert_eq!(reloaded.ui.theme, wordcraft_ui_egui::theme::Appearance::Dark);
        assert_eq!(PrefsSync::new(Some(stored)).changed(&reloaded), None, "restoring doesn't write back");
    }

    /// Card 540: choices whose only switch was on the engine's Options page start as usual again,
    /// are stored that way, and leave the choices beside them alone.
    #[test]
    fn choices_without_a_switch_start_as_usual() {
        let kept = json!({
            "uiScale": 200,
            "language": "de",
            "theme": "dark",
            "printBackgrounds": true,
            "editing": {"printMarkup": true, "overtype": true, "insertKeyOvertype": true, "typingReplacesSelection": false, "checkSpelling": false, "ignoreNumbers": false},
        });
        let mut before = app();
        before.apply_prefs(UiState::from_json(kept.to_string().as_bytes()).unwrap());
        let p = &before.session.prefs;
        assert!(p.print_markup && p.overtype && p.insert_key_overtype && !p.typing_replaces_selection, "the names are the engine's");
        assert_eq!((before.ui.interface_size.percent(), before.ui.language.as_str()), (Some(200), "de"));

        let mut a = app();
        restore(&mut a, Some(&kept.to_string()));
        let p = &a.session.prefs;
        assert_eq!((p.print_markup, p.overtype, p.insert_key_overtype, p.typing_replaces_selection), (false, false, false, true));
        assert_eq!((a.ui.interface_size, a.ui.language.as_str()), (InterfaceSize::AUTO, "auto"));
        assert_eq!(a.ui.theme, wordcraft_ui_egui::theme::Appearance::Dark);
        assert!(a.ui.print_backgrounds && !p.ignore_numbers, "a choice that isn't on the list stays");
        let stored = PrefsSync::new(Some(kept.to_string())).changed(&a).expect("the repair is stored");
        assert!(!UiState::from_json(stored.as_bytes()).unwrap().editing.overtype);
    }

    /// Card 627: the unit is the account's. One kept in this browser is not used, and none is kept.
    #[test]
    fn a_unit_is_not_kept_in_the_browser() {
        let kept = r#"{"editing": {"measurementUnits": "inches", "ignoreNumbers": false}}"#;
        let mut before = app();
        before.apply_prefs(UiState::from_json(kept.as_bytes()).unwrap());
        assert_eq!(before.session.prefs.units, Some(wordcraft_geom::Unit::Inches), "the name is the engine's");
        let mut a = app();
        restore(&mut a, Some(kept));
        assert_eq!((a.session.prefs.units, a.session.prefs.ignore_numbers), (None, false));
        a.session.prefs.units = Some(wordcraft_geom::Unit::Centimeters);
        let stored = PrefsSync::new(Some(kept.into())).changed(&a).expect("the repair is stored");
        assert_eq!(UiState::from_json(stored.as_bytes()).unwrap().editing.units, None);
    }

    /// Card 627: the switches of the corrections are the account's. Those kept in this browser are not
    /// used and none is kept; the own abbreviations stay.
    #[test]
    fn s627_only_the_own_abbreviations_are_kept_in_the_browser() {
        let kept = json!({"editing": {"ignoreNumbers": false, "autocorrect": {
            "smartQuotes": false, "enabled": false, "boldItalic": true, "exceptions": ["there."], "initialCapsExceptions": ["TWo"],
            "entries": [["brb", "be right back"]], "removed": ["teh"],
        }}})
        .to_string();
        let mut before = app();
        before.apply_prefs(UiState::from_json(kept.as_bytes()).unwrap());
        let ac = &before.session.prefs.autocorrect;
        assert!(!ac.smart_quotes && !ac.enabled && ac.bold_italic && ac.exceptions.len() == 1, "the names are the engine's");

        let own = |a: &WordApp| {
            let ac = &a.session.prefs.autocorrect;
            (ac.entries.clone(), ac.removed.clone())
        };
        let want = (vec![("brb".to_string(), "be right back".to_string())], vec!["teh".to_string()]);
        let mut a = app();
        restore(&mut a, Some(&kept));
        let ac = &a.session.prefs.autocorrect;
        assert!(ac.smart_quotes && ac.enabled && !ac.bold_italic && ac.exceptions.is_empty() && ac.initial_caps_exceptions.is_empty());
        assert_eq!(own(&a), want);
        a.session.prefs.autocorrect.dashes = false;
        let stored = PrefsSync::new(Some(kept)).changed(&a).expect("the repair is stored");
        let after = UiState::from_json(stored.as_bytes()).unwrap().editing.autocorrect;
        assert!(after.dashes && after.enabled && after.smart_quotes && after.exceptions.is_empty(), "no switch is written");
        let mut again = app();
        restore(&mut again, Some(&stored));
        assert_eq!(own(&again), want, "the own ones survive reading and writing");
    }

    /// Card 634: in the browser the own words carry the account they belong to, so they are never in
    /// these preferences. A copy from an earlier version is taken out.
    #[test]
    fn s634_own_words_stay_out_of_the_preferences() {
        let _alone = crate::words::alone_with_the_list();
        let mut a = app();
        wordcraft_engine::proof::add_word("qzprefsword");
        let with = PrefsSync::new(None).changed(&a).unwrap();
        assert!(with.contains("qzprefsword"), "the desktop program keeps them here");
        let mut sync = PrefsSync::new(Some(with.clone())).without_words(vec![]);
        let without = sync.changed(&a).expect("the copy in the browser is written over");
        assert!(!without.contains("qzprefsword"));
        a.run("ui.theme", json!({"value": "dark"})).unwrap();
        assert!(!sync.changed(&a).unwrap().contains("qzprefsword"));

        let (words, rest) = take_words(&with);
        assert!(words.contains(&"qzprefsword".to_string()) && !rest.contains("qzprefsword"), "{words:?}");
        let all = |s: &str| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(s).unwrap();
        assert_eq!(all(&rest).len() + 1, all(&with).len(), "nothing else is taken out");
        for junk in ["", "not json", "[1,2]", r#"{"dictionary":"x"}"#, r#"{"theme":"dark"}"#] {
            assert!(take_words(junk).0.is_empty(), "{junk}");
        }
        // This browser keeps nothing (its storage is full): the words stay in the preferences.
        let (rest, left) = move_words(&with, &starbase_spell::word_sync::Nowhere);
        assert!(left.contains(&"qzprefsword".to_string()) && !rest.contains("qzprefsword"));
        let again = PrefsSync::new(None).without_words(left.clone()).changed(&a).unwrap();
        assert_eq!(take_words(&again).0, left, "they are not lost");
        wordcraft_engine::proof::remove_word("qzprefsword");
    }

    /// The interface size under its older name is not brought back on the first frame.
    #[test]
    fn an_old_interface_size_is_not_brought_back() {
        for (old, zoom) in [(false, 1.0), (true, 1.5)] {
            let mut a = app();
            let kept = r#"{"interfaceSize": 150}"#;
            if old {
                a.apply_prefs(UiState::from_json(kept.as_bytes()).unwrap())
            } else {
                restore(&mut a, Some(kept))
            }
            let ctx = egui::Context::default();
            for _ in 0..3 {
                let mut input = egui::RawInput::default();
                input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.0);
                ctx.run_ui(input, |ui| a.logic(ui.ctx())).drop_without_applying_deltas();
            }
            assert!((ctx.zoom_factor() - zoom).abs() < 0.01, "engine alone: {old}, zoom {}", ctx.zoom_factor());
        }
    }

    #[test]
    fn junk_storage_keeps_defaults() {
        for junk in [None, Some(""), Some("not json"), Some("[1,2]"), Some("{\"theme\":42}")] {
            let mut a = app();
            restore(&mut a, junk);
            assert_eq!(a.ui.theme, wordcraft_ui_egui::theme::Appearance::System, "junk keeps the default appearance");
        }
    }
}

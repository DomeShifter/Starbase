//! StarSheets: a spreadsheet for the web that looks and works like Google Sheets, built on
//! GridCraft's engine and grid (see README.md and docs/architecture.md).
//!
//! Build the web app with `trunk build --release` from `app/` after `scripts/fetch-upstream.sh`.
//! `cargo build -p starsheets` builds the desktop program instead (native.rs).
// Windows release builds are windowed programs: no console window opens beside them.
// `--version`/`--help` join the terminal that started them (starbase_connect::attach_terminal).
#![recursion_limit = "256"] // the Photos test-state json! has grown past the default
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

#[cfg(target_arch = "wasm32")]
mod account;
// Declared here, not in account/mod.rs: that file is built for the browser only, so its tests would never run.
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/backups.rs"]
mod account_backups;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/had_accounts.rs"]
mod account_had_accounts;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/paths.rs"]
mod account_paths;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/pure.rs"]
mod account_pure;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/removal.rs"]
mod account_removal;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/removal_words.rs"]
mod account_removal_words;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/set_password.rs"]
mod account_set_password;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/start.rs"]
mod account_start;
#[cfg(any(target_arch = "wasm32", test))]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[path = "account/updates.rs"]
mod account_updates;
#[cfg(any(target_arch = "wasm32", test))]
mod aitags;
mod appearance;
#[cfg(any(target_arch = "wasm32", test))]
mod arrived;
#[cfg(test)]
mod arrived_tests;
#[cfg(target_arch = "wasm32")]
mod avatar;
mod avatarcrop;
#[cfg(any(target_arch = "wasm32", test))]
mod avatarretry;
// The leave-page guard: its rule is tested natively.
mod altcolours;
mod autolink;
mod bottom;
#[cfg(any(target_arch = "wasm32", test))]
mod busyrule;
mod calcpreview;
#[cfg(test)]
mod cell_loss_tests;
mod formulabox;
// The shared pointer check, by path: it is its crate's test code.
mod cfpanel;
mod chartpanel;
mod colourpicker;
#[cfg(test)]
mod dark_colours_tests;
#[cfg(test)]
mod downloads_tests;
mod hookgate;
#[cfg(test)]
mod house_targets_tests;
#[cfg(test)]
mod house_words_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../../crates/design/src/ui/pointer_check.rs"]
mod pointer_check;
#[cfg(any(target_arch = "wasm32", test))]
mod restore_words;
#[cfg(test)]
mod rowwrapfit_tests;
#[cfg(test)]
mod settings_frame_tests;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod signin_again;
#[cfg(test)]
mod signin_again_tests;
#[cfg(test)]
mod slowsheet_parse_profile_tests;
#[cfg(test)]
mod slowsheet_profile_tests;
#[cfg(test)]
mod smartfill_account_tests;
#[cfg(test)]
mod smartfill_quiet_tests;
#[cfg(test)]
mod smartfill_setting_tests;
#[cfg(test)]
mod stale_change_tests;
#[cfg(test)]
mod suggest_switches_tests;
#[cfg(any(target_arch = "wasm32", test))]
mod unload_guard;
// The web app's "continue to" after sign-in; its check is also tested natively.
#[cfg(any(target_arch = "wasm32", test))]
mod continueto;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod copy_name_tests;
#[cfg(any(target_arch = "wasm32", test))]
mod copyjob;
#[cfg(target_arch = "wasm32")]
mod copyto;
mod currency;
mod customdate;
mod customnumber;
mod datepicker;
#[cfg(any(target_arch = "wasm32", test))]
mod draft;
mod dvpanel;
mod editmenu;
mod emacs_keys;
mod errortip;
mod external;
#[cfg(target_arch = "wasm32")]
mod filebrowser;
#[cfg(any(target_arch = "wasm32", test))]
mod filename;
#[cfg(test)]
mod filename_tests;
#[cfg(target_arch = "wasm32")]
mod files;
mod findreplace;
#[cfg(any(target_arch = "wasm32", test))]
mod folderlist;
mod folderpick;
mod foldertree;
mod fonts;
mod formulaimages;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod grid_enter_arrow_tests;
mod home;
mod hostdata;
mod house;
mod icons;
#[cfg(target_arch = "wasm32")]
mod images;
mod importbar;
mod input;
mod kept_keys;
#[cfg(any(target_arch = "wasm32", test))]
mod notopen;
// `?test` click-by-label: AccessKit labels as test-hook targets (label_targets.rs).
#[cfg(test)]
mod about_tests;
#[cfg(test)]
mod after_history_tests;
#[cfg(test)]
mod help_menu_tests;
mod label_targets;
mod linkcard;
#[cfg(target_arch = "wasm32")]
mod live;
mod liveline;
#[cfg(not(target_arch = "wasm32"))]
mod localstore;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod localstore_names_tests;
mod mapdetail;
#[cfg(test)]
mod menu_claims_tests;
mod menu_help;
#[cfg(test)]
mod menu_help_tests;
#[cfg(test)]
mod menu_hover_tests;
mod menuactions;
#[cfg(test)]
mod menus_tests;
mod merge;
mod messages;
mod moving;
mod namespanel;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod notes;
#[cfg(any(target_arch = "wasm32", test))]
mod onesheet;
#[cfg(test)]
mod onesheet_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod open_cell_moves_tests;
#[cfg(any(test, target_arch = "wasm32"))]
mod opencell;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod own_sheet_tests;
mod ownsheet;
#[cfg(test)]
mod page_format_tests;
#[cfg(test)]
mod panel_number_tests;
mod panels;
mod pasteprompt;
#[cfg(any(target_arch = "wasm32", test))]
mod pdf_wait;
#[cfg(test)]
mod pdf_wait_tests;
mod pivotpanel;
#[cfg(any(test, target_arch = "wasm32"))]
mod place;
mod placemove;
mod prefetch;
#[cfg(target_arch = "wasm32")]
mod prefs;
#[cfg(any(target_arch = "wasm32", test))]
mod print;
#[cfg(target_arch = "wasm32")]
mod print_letters;
mod protectpanel;
// Card 355 S3f: a public link opens a read-only viewer (its rules are tested natively).
#[cfg(any(target_arch = "wasm32", test))]
mod public;
mod refs;
#[cfg(not(target_arch = "wasm32"))]
mod remote;
mod retrying;
#[cfg(any(target_arch = "wasm32", test))]
mod savepause;
#[cfg(test)]
mod savepause_tests;
#[cfg(any(target_arch = "wasm32", test))]
mod server_folders;
mod settings;
#[cfg(target_arch = "wasm32")]
mod share;
mod sheets_formulas;
mod shell;
mod shortcuts;
mod smartfill;
mod spelling;
mod spellprefs;
mod store;
#[cfg(test)]
mod store_kinds_tests;
mod tabicon;
#[cfg(target_arch = "wasm32")]
mod testhook;
#[cfg(test)]
mod testregion;
#[cfg(target_arch = "wasm32")]
mod textmenu;
mod theme;
mod typed;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod undo_box_tests;
#[cfg(not(target_arch = "wasm32"))]
mod updates;
// File › Version history: the web app's (files keep their versions on the server); also built
// for its tests.
#[cfg(any(target_arch = "wasm32", test))]
mod versions;
#[cfg(target_arch = "wasm32")]
mod web;
mod workbookmark;

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    native::main()
}

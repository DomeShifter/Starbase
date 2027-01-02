//! StarDocs: a Google Docs-style word processor in the browser and on the desktop, on
//! WordCraft's engine. Adapted from WordCraft's apps/wordcraft-web (MIT OR Apache-2.0); our window
//! is in `shell`, shared by both: the browser runs it through `web`, the desktop program
//! (`stardocs [FILE]`, local files) through `native`.
//!
//! Upstream notes, kept: WordCraft in the browser.
//!
//! Runs the same [`wordcraft_ui_egui::WordApp`] as the desktop app through eframe's web runner
//! (WebGL2 through glow; upstream uses wgpu). Build with `trunk build --release` from this
//! directory (output in `dist/web`).
//!
//! Differences from the desktop app: no TCP control channel; Open and Insert › Pictures use the
//! browser file picker (bytes arrive through `Services::inbox`); Save and Export download.
//! Preferences (theme, interface size, editing options…) are kept in `localStorage` (`prefs`).
//! URL flags: `?sample` opens the sample document.
// Windows release builds are windowed programs: no console window opens beside them.
// `--version`/`--help` join the terminal that started them (starbase_connect::attach_terminal).
#![recursion_limit = "256"] // the test hook's json! in shell.rs has grown past the default
#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

// The window and what it needs: both the browser and the desktop.
mod account_region;
mod after_window;
mod borders;
mod borders_window;
mod bundled_fonts;
mod character_pictures;
mod characters;
mod columns;
mod columns_window;
mod corrections;
// Shared with Sheets (one definition): Ctrl+H/K/U/W never edit a text box the Emacs way.
#[path = "../../../starsheets/app/src/emacs_keys.rs"]
mod emacs_keys;
// A commenter's ids against the server's (server.rs); tested natively.
#[cfg(any(target_arch = "wasm32", test))]
mod comment_ids;
#[cfg(any(target_arch = "wasm32", test))]
mod comment_merge;
#[cfg(any(target_arch = "wasm32", test))]
mod comments_only;
mod details;
mod download;
mod find_row;
mod icons;
mod image_options;
mod image_window;
#[cfg(any(target_arch = "wasm32", test))]
mod joining;
// Card 631: the engine's keys that have no place in Docs; paper and unit from the account.
#[cfg(any(target_arch = "wasm32", test))]
mod keys_out;
mod lengths;
mod line_spacing;
mod link_window;
mod looks;
mod mystyles;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod output_tests;
mod own_windows;
mod page_setup;
mod paper_marks;
mod paragraph_window;
mod pasting;
#[cfg(any(target_arch = "wasm32", test))]
mod pdf_wait;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod pdf_wait_tests;
mod prefs;
#[cfg(any(target_arch = "wasm32", test))]
mod public;
mod shell;
mod shortcuts;
mod spelling_panel;
mod style_match;
mod styles_panel;
mod synonyms;
mod table_refusal;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the waiting is the browser's; tests call it"))]
mod template;
mod theme;
mod versions;
#[cfg(any(target_arch = "wasm32", test))]
mod who;
mod without_names;
mod without_names_window;
mod wordcount;

mod opening;
mod own_format;
#[cfg(any(target_arch = "wasm32", test))]
mod save_answer;
#[cfg(any(target_arch = "wasm32", test))]
mod save_fallback;
#[cfg(any(target_arch = "wasm32", test))]
mod saves;

// The browser.
#[cfg(target_arch = "wasm32")]
mod api;
#[cfg(target_arch = "wasm32")]
mod host;
#[cfg(target_arch = "wasm32")]
mod server;
#[cfg(target_arch = "wasm32")]
mod share;
#[cfg(target_arch = "wasm32")]
mod testhook;
#[cfg(target_arch = "wasm32")]
mod web;
// The account's own spelling words (words.rs): the bookkeeping builds natively for its tests.
// English spelling from the shared dictionaries (downloaded on the web, not built in).
mod dict;
mod own_word_menu;
mod settings_window;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "sent and read in the browser and the tests"))]
mod words;
// Grammar checking through Starbase's shared background checker (web only).
#[cfg(target_arch = "wasm32")]
mod grammar;

// The desktop: the document is a local file (`localfile` stands where the browser's server link
// does), and there is no Share dialog without a server.
#[cfg(not(target_arch = "wasm32"))]
mod connect;
#[cfg(not(target_arch = "wasm32"))]
mod localfile;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
mod native_stubs;
#[cfg(not(target_arch = "wasm32"))]
mod serverfile;
#[cfg(not(target_arch = "wasm32"))]
mod updates;
#[cfg(not(target_arch = "wasm32"))]
use localfile as server;
#[cfg(not(target_arch = "wasm32"))]
use native_stubs::share;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod about_tests;
// Cards 631, 622, 623: keys that are out, grey rows for viewers, paper and unit, Word count, Columns.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod columns_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod columns_window_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod copy_name_tests;
#[cfg(test)]
mod corrections_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod help_menu_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod image_window_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod keys_out_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod languages_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod menu_face_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod menu_rows_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod menus_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod own_windows_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod page_dark_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod page_units_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod paragraph_window_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod word_count_tests;
// Card 626: Insert > Special characters.
#[cfg(test)]
mod characters_tests;
#[cfg(test)]
mod emoji_panel_tests;
// Card 624: what Borders and shading changes, and what it leaves alone.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod borders_kinds_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod borders_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod borders_window_tests;
// Card 630: Page setup changes what is touched, and nothing else.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod page_setup_tests;
// Card 618: every character Docs puts in a document itself can be drawn, and a tick box keeps its size.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod drawn_characters_tests;
// Card 524: a comment inside a field stays on its words.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod field_comments_tests;
// Card 619: the line spacing menu, in the toolbar and in Format.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod line_spacing_tests;
// Card 517: an emoji typed in Word is kept.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod local_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod menu_paste_tests;
// Scroll bars that show wherever the pointer is.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod scroll_bars_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod word_emoji_tests;
// Card 499: the server's blank document and templates, read by the real engine.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod new_file_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod paste_html_tests;
// Card 484: a copy that works takes the message of the refused one away.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod copy_says_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod paste_limits_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod paste_table_tests;
#[cfg(test)]
mod role_person_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod shell_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod spelling_panel_tests;
#[cfg(test)]
mod styles_panel_tests;
// Card 540: File > Print is the only one of the engine's File pages.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod print_page_tests;
// Card 540: a copy saved from Print is a download and changes nothing about the open file.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod print_copy_tests;
// Card 458: only the file's own document is saved.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod own_tests;
// Card 359: deleting all of a comment's text deletes the comment (and its replies).
#[cfg(all(test, not(target_arch = "wasm32")))]
mod comment_delete_tests;
// Card 360: the suggestion card in the margin (click a suggestion, tick or cross).
#[cfg(all(test, not(target_arch = "wasm32")))]
mod suggestion_card_tests;
// Card 360 S3: the suggestions in the Comments panel.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod suggestion_panel_tests;
// Card 559: the arrow over cards and around the page. The check is the shared one, by path (its crate's test code).
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../../../starsheets/crates/design/src/ui/pointer_check.rs"]
mod pointer_check;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod pointer_tests;
// Card 360 S4: Accept all / Reject all in the Comments panel header.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod suggestion_settle_all_tests;
// Card 497: the panel counts every open change, a folder move keeps the mode, Suggesting has a colour.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod suggesting_count_tests;
// Card 497: table changes that can't be suggestions are refused, and the message about it.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod suggesting_table_tests;

// Card 497: Undo and Redo leave Editing or Suggesting as it is.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod mode_undo_tests;

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    native::main()
}

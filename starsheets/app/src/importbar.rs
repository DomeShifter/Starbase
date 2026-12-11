//! IMPORTRANGE consent, as in Google Sheets ("You need to connect these sheets · Allow access"):
//! a formula that reads another file shows #REF! until someone who can edit this spreadsheet and
//! can open the other file allows it (the server reads the source with that person's
//! permissions, never a reader's: card 61, step H2). This module draws the slim bar under the
//! toolbar that names the file and has an Allow button (`POST /api/files/<id>/imports`), shows
//! "Loading" while the server reads a source, and gives errortip.rs the words for the #REF!
//! cells an import makes. Server side: crates/server/src/imports.rs.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // the bar runs in the web app; the desktop build compiles it unused

use std::cell::RefCell;
use std::collections::BTreeMap;

use egui::{Frame, Margin, RichText, Ui};
use gridcraft_ui_egui::SheetApp;
use serde_json::{Value as Json, json};

use crate::{house, theme};

/// The most sources the bar names (a sheet importing from dozens of files names the first ones).
const MAX_SHOWN: usize = 3;

/// What the open spreadsheet's IMPORTRANGE formulas are waiting for, from `imports.list`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Sources nobody allowed yet (or whose allower lost access), in formula order, no repeats.
    pub need: Vec<String>,
    /// Imports the server hasn't answered yet (no data, no error).
    pub waiting: usize,
    /// Cell (`Sheet1!B2`) → its import's state (`waiting`, or an error name such as
    /// `needsAccess`) and source.
    pub cells: BTreeMap<String, (String, String)>,
}

/// Reads an `imports.list` answer.
pub fn summarize(list: &Json) -> Summary {
    let mut out = Summary::default();
    for i in list["imports"].as_array().into_iter().flatten() {
        let state = match i["state"].as_str() {
            Some("waiting") => "waiting",
            Some("error") => i["error"].as_str().unwrap_or("notFound"),
            _ => continue,
        };
        if state == "waiting" {
            out.waiting += 1;
        }
        if state == "needsAccess"
            && let Some(src) = i["source"].as_str()
            && !out.need.iter().any(|s| s == src)
        {
            out.need.push(src.to_string());
        }
        for c in i["cells"].as_array().into_iter().flatten().filter_map(Json::as_str) {
            out.cells.insert(c.to_string(), (state.to_string(), i["source"].as_str().unwrap_or_default().to_string()));
        }
    }
    out
}

/// What a #REF! cell that IMPORTRANGE made means, by its import's state.
pub fn explain(state: &str) -> &'static str {
    match state {
        "waiting" => "Loading the data from the other file…",
        "needsAccess" => {
            "This formula reads another file (IMPORTRANGE). It shows that file's data only after someone who can edit this spreadsheet and can open the other file presses Allow in the bar above the sheet. If this worked before, the person who allowed it can no longer open the other file."
        }
        "notFound" => {
            "IMPORTRANGE can't open that file: it was deleted or moved to the Bin, the link is wrong, or you can't open it. Use the file's link (Share, then Copy link) or its code as the first part."
        }
        "badRange" => {
            "The other file has no such range. Check the sheet name and cells in the formula's second part, such as \"Sheet1!A1:C10\", or a named range that exists in that file, such as \"cityPop\"."
        }
        "tooLarge" => "That range is too big to import (at most 50,000 cells). Import a smaller range.",
        "circular" => "The other file imports from this one (directly or through other files), so neither can settle. Remove one of the imports.",
        _ => "IMPORTRANGE couldn't read the other file.",
    }
}

#[derive(Default)]
struct State {
    /// The open spreadsheet's uid, server file and what its summary was made from.
    uid: u64,
    file: Option<String>,
    seen: Option<(u64, u64, usize)>,
    summary: Summary,
    /// Sources the person allowed in this tab: shown as Loading until the server's data arrives.
    loading: Vec<String>,
    /// Sources whose Allow request is on its way.
    asking: Vec<String>,
    /// The server's answer to the last refused Allow.
    refused: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Called each frame (before drawing) with the open spreadsheet and its file on the server.
/// Re-reads the imports only when the workbook changed.
pub fn note(app: &mut SheetApp, file: Option<String>) {
    let Some(d) = app.session.active() else { return };
    let key = (d.uid, d.revision, std::sync::Arc::as_ptr(&d.wb) as usize);
    let fresh = STATE.with_borrow(|s| s.seen != Some(key) || s.file != file);
    if !fresh {
        return;
    }
    // A scan of the formulas, once per change of the workbook (not per frame).
    let list = app.session.execute("imports.list", json!({})).unwrap_or(Json::Null);
    let summary = summarize(&list);
    STATE.with_borrow_mut(|s| {
        if s.uid != key.0 || s.file != file {
            s.loading.clear();
            s.asking.clear();
            s.refused = None;
        }
        s.uid = key.0;
        s.file = file;
        s.seen = Some(key);
        // Loading ends when the source no longer needs access (its data or another error came).
        s.loading.retain(|src| summary.need.contains(src));
        s.summary = summary;
    });
}

/// The import state of a cell (`Sheet1!B2`) the open spreadsheet's IMPORTRANGE fills, if any.
pub fn cell_state(name: &str) -> Option<String> {
    STATE.with_borrow(|s| {
        let (st, src) = s.summary.cells.get(name)?;
        // Allowed in this tab and being read: Loading, not "needs access".
        if st == "needsAccess" && s.loading.contains(src) { Some("waiting".into()) } else { Some(st.clone()) }
    })
}

/// Sources still waiting for Allow (not being loaded).
fn pending() -> Vec<String> {
    STATE.with_borrow(|s| s.summary.need.iter().filter(|x| !s.loading.contains(x) && !s.asking.contains(x)).cloned().collect())
}

/// For the `&test` hook.
pub fn state() -> Json {
    STATE.with_borrow(|s| {
        json!({
            "need": s.summary.need,
            "waiting": s.summary.waiting,
            "loading": s.loading,
            "asking": s.asking,
            "refused": s.refused,
            "bar": if !s.summary.need.is_empty() && s.file.is_some() { "allow" } else if s.summary.waiting > 0 || !s.loading.is_empty() { "loading" } else { "none" },
        })
    })
}

/// The person pressed Allow: asks the server to allow every source still waiting.
fn allow(ctx: &egui::Context) {
    let Some(file) = STATE.with_borrow(|s| s.file.clone()) else { return };
    let sources = pending();
    STATE.with_borrow_mut(|s| {
        s.refused = None;
        s.asking.extend(sources.iter().cloned());
    });
    #[cfg(target_arch = "wasm32")]
    for src in sources {
        send(file.clone(), src, ctx.clone());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (file, sources, ctx);
}

/// The server's answer to one Allow: Ok → Loading until the data arrives, else the refusal.
fn answered(source: &str, reply: Result<(u16, Vec<u8>), String>) {
    STATE.with_borrow_mut(|s| {
        s.asking.retain(|x| x != source);
        match reply {
            Ok((200, _)) => {
                if s.summary.need.iter().any(|x| x == source) && !s.loading.iter().any(|x| x == source) {
                    s.loading.push(source.to_string());
                }
            }
            Ok((403, _)) => s.refused = Some("Only someone who can edit this spreadsheet can allow it to read other files.".into()),
            Ok((401, _)) => s.refused = Some("Sign in to allow this spreadsheet to read other files.".into()),
            Ok((_, body)) => {
                let msg = serde_json::from_slice::<Json>(&body).ok().and_then(|v| v["error"].as_str().map(str::to_string));
                s.refused = Some(msg.unwrap_or_else(|| "File not found or you can't open it.".into()));
            }
            Err(_) => s.refused = Some("Couldn't reach the server. Try Allow again.".into()),
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn send(file: String, source: String, ctx: egui::Context) {
    use crate::store::Method;
    wasm_bindgen_futures::spawn_local(async move {
        let url = format!("api/files/{}/imports", crate::files::enc(&file));
        let body = serde_json::to_vec(&json!({ "source": source })).unwrap_or_default();
        let reply = crate::files::fetch(Method::Post, &url, Some(body), None).await.map(|(code, _, b)| (code, b));
        answered(&source, reply);
        ctx.request_repaint();
    });
}

/// A source as the bar names it: a link's file ID, shortened.
fn short(source: &str) -> String {
    let id = source.trim_end_matches('/').rsplit(['/', '=']).next().unwrap_or(source);
    if id.chars().count() > 24 { format!("{}…", id.chars().take(23).collect::<String>()) } else { id.to_string() }
}

/// The slim bar under the toolbar: Allow while a source needs access, Loading while one is read.
pub fn bar(ui: &mut Ui) {
    let (need, loading, asking, refused, has_file, waiting) =
        STATE.with_borrow(|s| (s.summary.need.clone(), s.loading.clone(), s.asking.clone(), s.refused.clone(), s.file.is_some(), s.summary.waiting));
    let pending: Vec<&String> = need.iter().filter(|x| !loading.contains(x) && !asking.contains(x)).collect();
    let busy = !loading.is_empty() || !asking.is_empty() || waiting > 0;
    if (pending.is_empty() || !has_file) && !busy && refused.is_none() {
        return;
    }
    let ctx = ui.ctx().clone();
    egui::Panel::top("starsheets_import_bar")
        .show_separator_line(false)
        .exact_size(36.0)
        .frame(Frame::NONE.fill(theme::page()).inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 4 }))
        .show(ui, |ui| {
            Frame::NONE.fill(theme::look().selected).corner_radius(house::PANEL_RADIUS).inner_margin(Margin::symmetric(house::M as i8, house::XS as i8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Right to left: the Allow button is placed first, at the right edge, so a long text can
                // never push it out of the bar; the text takes what is left and truncates (card 325).
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let asking_now = !pending.is_empty() && has_file;
                    if asking_now {
                        let b = ui.add(house::secondary_in("Allow", house::look().accent)).on_hover_text(
                            "Let this spreadsheet read those files (remembered for this file, for everyone who opens it)",
                        );
                        house::target(ui.ctx(), "imports:allow", b.rect);
                        if b.clicked() {
                            allow(&ctx);
                        }
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if let Some(img) = crate::icons::icon("link") {
                            ui.add(img.fit_to_exact_size(egui::vec2(16.0, 16.0)));
                        }
                        if let Some(msg) = &refused {
                            let l = ui.add(egui::Label::new(RichText::new(msg).size(house::BODY).color(house::ERROR)).truncate()).on_hover_text(msg);
                            house::target(ui.ctx(), "imports:refused", l.rect);
                        } else if asking_now {
                            let names: Vec<String> = pending.iter().take(MAX_SHOWN).map(|s| short(s)).collect();
                            let more = pending.len().saturating_sub(MAX_SHOWN);
                            let what = if pending.len() == 1 {
                                format!("A formula here wants to read another file ({})", names[0])
                            } else if more > 0 {
                                format!("Formulas here want to read {} other files ({} and {more} more)", pending.len(), names.join(", "))
                            } else {
                                format!("Formulas here want to read {} other files ({})", pending.len(), names.join(", "))
                            };
                            let l = ui.add(egui::Label::new(RichText::new(what).size(house::BODY).color(theme::text())).truncate()).on_hover_text(
                                "IMPORTRANGE shows another file's data here. It stays #REF! until someone who can edit this spreadsheet and can open that file allows it: everyone who can open this spreadsheet will then see that data.",
                            );
                            house::target(ui.ctx(), "imports:text", l.rect);
                        } else if busy {
                            let l = ui.add(egui::Label::new(RichText::new("Loading data from another file…").size(house::BODY).color(theme::text())).truncate());
                            house::target(ui.ctx(), "imports:loading", l.rect);
                        }
                    });
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Json {
        json!({"imports": [
            {"source": "abc", "range": "A1:B2", "cells": ["Sheet1!A1"], "state": "error", "error": "needsAccess"},
            {"source": "abc", "range": "C1", "cells": ["Sheet1!D1"], "state": "error", "error": "needsAccess"},
            {"source": "xyz", "range": "A1", "cells": ["Sheet1!A5"], "state": "waiting"},
            {"source": "ok", "range": "A1", "cells": ["Sheet1!A9"], "state": "ready", "rows": 1, "cols": 1},
            {"source": "gone", "range": "A1", "cells": ["Sheet2!B2"], "state": "error", "error": "notFound"}
        ], "unused": []})
    }

    fn reset(file: Option<&str>) {
        STATE.with_borrow_mut(|s| {
            *s = State::default();
            s.file = file.map(str::to_string);
            s.summary = summarize(&list());
        });
    }

    #[test]
    fn the_list_names_each_source_once_and_each_cell_its_state() {
        let s = summarize(&list());
        assert_eq!(s.need, ["abc"]);
        assert_eq!(s.waiting, 1);
        assert_eq!(s.cells["Sheet1!A1"].0, "needsAccess");
        assert_eq!(s.cells["Sheet1!A5"].0, "waiting");
        assert_eq!(s.cells["Sheet2!B2"].0, "notFound");
        assert!(!s.cells.contains_key("Sheet1!A9"), "ready cells show data, not an error");
        assert_eq!(summarize(&Json::Null), Summary::default());
    }

    #[test]
    fn every_import_error_has_words() {
        for st in ["waiting", "needsAccess", "notFound", "badRange", "tooLarge", "circular", "other"] {
            assert!(explain(st).len() > 20, "{st}");
        }
    }

    #[test]
    fn the_hover_texts_say_what_to_do() {
        let t = |st| explain(st);
        assert!(t("notFound").contains("deleted or moved to the Bin") && t("notFound").contains("the link is wrong"));
        assert!(t("notFound").contains("can't open it"), "deleted and not-yours give the same answer");
        assert!(t("needsAccess").contains("If this worked before"));
        assert!(t("needsAccess").contains("can no longer open the other file"));
        assert!(t("circular").contains("imports from this one (directly or through other files)"));
        assert!(t("badRange").contains("a named range") && t("badRange").contains("cityPop"));
        assert!(t("tooLarge").contains("50,000"));
        let all = ["waiting", "needsAccess", "notFound", "badRange", "tooLarge", "circular", "other"];
        let texts: std::collections::HashSet<_> = all.iter().map(|s| t(s)).collect();
        assert_eq!(texts.len(), all.len(), "every state has its own words");
    }

    #[test]
    fn allow_asks_then_loads_until_the_data_comes() {
        reset(Some("dest"));
        assert_eq!(state()["bar"], "allow");
        allow(&egui::Context::default());
        assert_eq!(state()["asking"], json!(["abc"]));
        assert!(pending().is_empty(), "not asked twice");
        answered("abc", Ok((200, b"{}".to_vec())));
        assert_eq!(state()["loading"], json!(["abc"]));
        assert_eq!(cell_state("Sheet1!A1").as_deref(), Some("waiting"), "Loading, not 'needs access'");
        assert_eq!(cell_state("Sheet2!B2").as_deref(), Some("notFound"));
    }

    #[test]
    fn a_refused_allow_shows_the_servers_words() {
        reset(Some("dest"));
        allow(&egui::Context::default());
        answered("abc", Ok((404, br#"{"error":"File not found or you can't open it."}"#.to_vec())));
        assert_eq!(state()["refused"], "File not found or you can't open it.");
        assert_eq!(pending(), ["abc"], "Allow can be pressed again");
        answered("abc", Ok((403, Vec::new())));
        assert!(state()["refused"].as_str().unwrap().contains("edit"));
    }

    #[test]
    fn short_names_a_link_by_its_id() {
        assert_eq!(short("https://example.org/sheets/?file=abc123"), "abc123");
        assert_eq!(short("abc123"), "abc123");
        assert!(short(&"x".repeat(40)).ends_with('…'));
    }

    /// Card 325: the Allow button is a real button inside the bar, however narrow the window or long the
    /// text, and pressing it sends the allow.
    fn bar_harness(width: f32) -> egui_kittest::Harness<'static, ()> {
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(width, 120.0)).with_accessibility_check(false).build_ui(|ui| bar(ui));
        h.run_steps(3);
        h
    }

    #[test]
    fn the_allow_button_is_inside_the_bar_and_clicking_it_allows() {
        use egui_kittest::kittest::Queryable;
        for width in [1280.0, 700.0, 420.0] {
            reset(Some("dest"));
            STATE.with_borrow_mut(|s| {
                s.summary.need = vec![
                    "a-very-long-file-identifier-1".into(),
                    "a-very-long-file-identifier-2".into(),
                    "a-very-long-file-identifier-3".into(),
                    "four".into(),
                ]
            });
            let mut h = bar_harness(width);
            let allow_rect = house::target_rect(&h.ctx, "imports:allow").unwrap_or_else(|| panic!("Allow target missing at width {width}"));
            let bar_rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(width, 40.0));
            assert!(bar_rect.contains_rect(allow_rect), "Allow {allow_rect:?} inside the bar {bar_rect:?} at width {width}");
            assert!(allow_rect.width() >= 40.0, "a real button, not a sliver: {allow_rect:?}");
            h.get_by_label("Allow").click();
            h.run_steps(3);
            assert_eq!(state()["asking"].as_array().map(|a| a.len()), Some(4), "the click sent the allow at width {width}");
        }
    }
}

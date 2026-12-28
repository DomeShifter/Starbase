//! Card 348 P0: every starting value of `PhotoMode`, written down from its hand-written `Default`
//! before that became a derived one. The pattern has no `..`: a new slot must be added here too.

use super::*;

#[test]
fn photomode_starting_values_are_unchanged() {
    #[rustfmt::skip]
    let PhotoMode {
        on, search_tab, drive_viewer, copy_offer, bin_asks, view_files, booted, hint_dismissed, hint_shown, folder, below, picks, sub, newest_first, pics,
        open_when_listed, enabled, can_enable, can_disable, can_add, loading, error, people_retry, list_error, waiting, reading, repaired,
        relist_until, listed_at, list_request, list_gen, months, poll_out, inbox, library_inbox, tex, asking, disp, ready,
        drawn_now, drawn_prev, hashtiles, looks, looks_shown, last_wanted, uploads_per_frame, retry_at, ratios, ratios_gen,
        flat, flat_builds, turning, turn, acts, failed, frame, viewer, reveal, info_faces, info_detail, info_edit, image_requests, stats,
        tile_heights, editor, alb, shared, map, dups, pick, lk, dated, folder_chip, ftree, counts, shared_counts, drive_counts,
        counts_asked, header_count, slideshow_in_menu, bg, bg_asked, bar_count, tree_side, up, shell, out, bg_open,
        keys_free, grid_keys, more_open, suggest_open, paste_keys, can_paste,
    } = PhotoMode::default();

    for (slot, got, want) in [
        ("sub", sub.0, true),
        ("newest_first", newest_first.0, true),
        ("can_add", can_add.0, true),
        ("on", on, false),
        ("drive_viewer", drive_viewer, false),
        ("copy_offer", copy_offer, false),
        ("bin_asks", bin_asks, false),
        ("booted", booted, false),
        ("hint_dismissed", hint_dismissed, false),
        ("hint_shown", hint_shown, false),
        ("can_enable", can_enable, false),
        ("can_disable", can_disable, false),
        ("loading", loading, false),
        ("reading", reading, false),
        ("poll_out", poll_out, false),
        ("counts_asked", counts_asked, false),
        ("slideshow_in_menu", slideshow_in_menu, false),
        ("bg_open", bg_open, false),
        ("keys_free", keys_free, false),
        ("more_open", more_open, false),
        ("suggest_open", suggest_open, false),
        ("can_paste", can_paste, false),
    ] {
        assert_eq!(got, want, "{slot}");
    }
    for (slot, got, want) in [("listed_at", listed_at.0, -1e9), ("bg_asked", bg_asked.0, -1e9), ("relist_until", relist_until, 0.0)] {
        assert_eq!(got, want, "{slot}");
    }
    for (slot, got, want) in [
        ("uploads_per_frame", uploads_per_frame.0 as u64, stats::UPLOADS_PER_FRAME as u64),
        ("tex.budget", tex.budget as u64, BUDGET as u64),
        ("tex.total", tex.total as u64, 0),
        ("disp.limit", disp.limit() as u64, AT_ONCE as u64),
        ("disp.inflight", disp.inflight() as u64, 0),
        ("disp.queued", disp.queued() as u64, 0),
        ("disp.sent", disp.sent(), 0),
        ("waiting", waiting, 0),
        ("list_request", list_request, 0),
        ("ratios_gen", ratios_gen, 0),
        ("flat_builds", flat_builds, 0),
        ("turning", turning.0 as u64, 0),
        ("turn", turn, 0),
        ("acts", acts, 0),
        ("frame", frame, 0),
        ("image_requests", image_requests, 0),
        ("paste_keys", paste_keys as u64, 0),
    ] {
        assert_eq!(got, want, "{slot}");
    }
    for (slot, empty) in [
        ("folder", folder.is_none()),
        ("picks", picks.is_none()),
        ("pics", pics.is_empty()),
        ("view_files", view_files.is_empty()),
        ("open_when_listed", open_when_listed.is_none()),
        ("enabled", enabled.is_none()),
        ("error", error.is_none()),
        ("list_error", list_error.is_none()),
        ("people_retry", people_retry.is_none()),
        ("repaired", repaired.is_none()),
        ("list_gen", list_gen.is_none()),
        ("inbox", inbox.lock().unwrap().is_empty()),
        ("library_inbox", library_inbox.lock().unwrap().is_empty()),
        ("two inboxes, not one", !Arc::ptr_eq(&inbox, &library_inbox)),
        ("tex", tex.len() == 0),
        ("asking", asking.is_empty()),
        ("ready", ready.is_empty()),
        ("drawn_now", drawn_now.is_empty()),
        ("drawn_prev", drawn_prev.is_empty()),
        ("looks", looks.is_empty()),
        ("looks_shown", looks_shown.is_empty()),
        ("last_wanted", last_wanted.is_empty()),
        ("retry_at", retry_at.is_empty()),
        ("ratios", ratios.is_empty()),
        ("flat", flat.is_none()),
        ("turning", turning.1.is_empty()),
        ("failed", failed.is_empty()),
        ("viewer", viewer.is_none()),
        ("reveal", reveal.is_none()),
        ("info_faces", info_faces.is_none()),
        ("info_detail", info_detail.is_none()),
        ("info_edit", info_edit.is_none()),
        ("tile_heights", tile_heights.is_empty()),
        ("editor", editor.is_none()),
        ("folder_chip", folder_chip.is_none()),
        ("counts", counts.is_none()),
        ("shared_counts", shared_counts.is_empty()),
        ("drive_counts", drive_counts.is_none()),
        ("header_count", header_count.is_none()),
        ("bg", bg.is_null()),
        ("bar_count", bar_count.is_none()),
        ("tree_side", tree_side.is_none()),
        ("out", out.is_empty()),
    ] {
        assert!(empty, "{slot} starts empty");
    }
    assert!(search_tab == albums::Tab::default(), "search_tab");
    // Records with a `Default` of their own, which P0 leaves alone: PhotoMode starts with exactly that.
    let _: (empty::Below, months::Months, hashtile::HashTiles, stats::Stats, albums::Albums) = (below, months, hashtiles, stats, alb);
    let _: (sharedpage::Shared, map::PlacesMap, dups::Dups, pick::Pick, locked::Locked) = (shared, map, dups, pick, lk);
    let _: grid_keys::GridKeys = grid_keys;
    let _: (timeline::Dated, crate::foldertree::Tree, upload::Uploads, shell::Shell) = (dated, ftree, up, shell);
}

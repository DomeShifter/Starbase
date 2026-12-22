//! What Settings > Backups says after a restore. Its own file, because account.rs is compiled for the
//! browser only and a test in there never runs.

use serde_json::Value as Json;

/// What a restore did, from the server's answer.
pub fn restored_words(v: &Json) -> String {
    let mut said = format!("Copied {} files into the folder \"{}\".", v["files"].as_u64().unwrap_or(0), v["folder"].as_str().unwrap_or(""));
    // Card 407 (James, 22 Dec): how many, never which.
    match v["drives_left_out"].as_u64().unwrap_or(0) {
        0 => {}
        1 => said.push_str(" 1 shared drive was left out: you are not in it, or it no longer exists. To get its files, ask one of its Managers to add you, then restore again."),
        n => said.push_str(&format!(
            " {n} shared drives were left out: you are not in them, or they no longer exist. To get their files, ask one of each drive's Managers to add you, then restore again."
        )),
    }
    // Card 212: files whose backup pieces were deleted outside Starbase are named.
    let left = v["skipped_count"].as_u64().unwrap_or(0);
    if left > 0 {
        let names: Vec<&str> = v["skipped"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
        let more = if left as usize > names.len() { ", \u{2026}" } else { "" };
        said.push_str(&format!(
            " {left} {} couldn't be restored because their backup pieces were deleted: {}{more}",
            if left == 1 { "file" } else { "files" },
            names.join(", ")
        ));
    }
    said
}

#[cfg(test)]
#[path = "restore_words_tests.rs"]
mod tests;

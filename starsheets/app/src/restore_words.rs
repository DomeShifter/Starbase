//! What Settings > Backups says after a restore, and about its folder. Its own file, because account.rs is compiled for the
//! browser only and a test in there never runs.

use serde_json::Value as Json;

/// What a restore did, from the server's answer.
pub fn restored_words(v: &Json) -> String {
    let mut said = format!("Copied {} files into the folder \"{}\".", v["files"].as_u64().unwrap_or(0), v["folder"].as_str().unwrap_or(""));
    match v["to"].as_str() {
        Some(_) if v["yours"] == true => said.push_str(" They are in your own files now."),
        Some(to) => said.push_str(&format!(" They are in {to}'s files now.")),
        None => {}
    }
    // Card 407 (James, 22 Dec): how many, never which.
    match v["drives_left_out"].as_u64().unwrap_or(0) {
        0 => {}
        1 => said.push_str(" 1 shared drive was left out: you are not in it, or it no longer exists. To get its files, ask one of its Managers to add you, then restore again. A deleted drive can be put back by hand: see the install guide."),
        n => said.push_str(&format!(
            " {n} shared drives were left out: you are not in them, or they no longer exist. To get their files, ask one of each drive's Managers to add you, then restore again. A deleted drive can be put back by hand: see the install guide."
        )),
    }
    // Card 212: files (and whole folders) whose backup pieces are gone are named.
    let left = v["skipped_count"].as_u64().unwrap_or(0);
    if left > 0 {
        let names: Vec<&str> = v["skipped"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
        let more = if left as usize > names.len() { ", \u{2026}" } else { "" };
        said.push_str(&format!(
            " {left} {} couldn't be restored, because pieces of this backup are missing or can't be read: {}{more}",
            if left == 1 { "item" } else { "items" },
            names.join(", ")
        ));
        if !more.is_empty() {
            said.push_str(&match v["skipped_list"].as_str() {
                Some(list) => format!(". All their names are in the file \"{list}\" in that folder."),
                None => ". The file with all their names couldn't be written. They are in the server's log.".to_string(),
            });
        }
    }
    said
}

/// While a restore runs (card 704), from `GET /api/backup/restoring`; None when that knows of none.
pub fn restoring_words(v: &Json) -> Option<String> {
    let all = v.as_object()?.get("all_files")?.as_u64()?;
    let n = starbase_design::vscroll::thousands;
    let now = if all == 0 {
        "Starbase is looking up which files are in that backup.".to_string()
    } else {
        let (done, size, all_size) = (v["files"].as_u64()?, v["size"].as_str()?, v["all_size"].as_str()?);
        let files = if all == 1 { "file" } else { "files" };
        format!("{} of {} {files} copied so far ({size} of {all_size}).", n(done), n(all))
    };
    Some(format!(
        "Restoring\u{2026} {now} A large backup can take hours, and goes on when you close this page. The new folder appears when everything is in it, in your files or in the files of the person they are for. If the server restarts before that, nothing is restored: start it again then."
    ))
}

/// A restore that ended after its page lost the connection (a proxy waits 10 minutes, say).
pub const ENDED_UNHEARD: &str = "The restore has ended, but its result didn't reach this page. Look for a new folder \"Restored from backup\" with that date: in your files, or in the files of the person or shared drive they were for (ask them if you can't look there). If it is there, the restore worked, and a file \"Not restored.txt\" in it names what couldn't be restored. If it isn't, nothing was restored.";

/// Under the backup folder (card 407): one that lies among the files, chosen before that was refused
/// or linked in there since.
pub fn backups_among_files_line(v: &Json) -> Option<String> {
    let place = match v["among_files"].as_str()? {
        "files" => "the files Starbase shows",
        _ => "Starbase's data folder",
    };
    Some(format!(
        "This folder lies inside {place}. Backups still run, but someone who can open it there and has the recovery key can read everyone's files and every shared drive. Choose a folder somewhere else."
    ))
}

/// Card 692: about a folder that is lost with the container (the backups', or the data folder).
pub fn wont_last_line(v: &Json) -> Option<String> {
    v["wont_last"].as_str().map(str::to_string)
}

#[cfg(test)]
#[path = "restore_words_tests.rs"]
mod tests;

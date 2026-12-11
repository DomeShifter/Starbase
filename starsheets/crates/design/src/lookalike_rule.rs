//! Card 319: may Keep bin this Look-alikes copy? The ONE rule, with no egui, so the server's
//! Keep-time check (`verify_keep`, server photos/lookalike_keep.rs) and the app's tick box
//! (`lookalikes::binnable`, app home/photos/lookalikes.rs) cannot drift apart (data reviews of
//! 2b-a1/2b-a2). Ownership, stars, albums, ratings and edits are checked by the server elsewhere
//! (Protect, `keep_reason`, at bin time); this rule is only what the page's answer said.

/// Why a copy is left where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The server put it in the stay bucket (starred, in an album, rated, edited, changed, close
    /// call, someone else's, still reading): never binned, whatever else is true.
    Stay,
    /// A separate photo taken a moment apart that the person did not tick.
    Moment,
    /// The best copy's own files while it is still the best.
    KeptByPage,
}

/// One copy as the page's answer described it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Copy<'a> {
    /// The server's bucket: `"keep" | "bin" | "stay"`; anything else (an older answer, Exact
    /// copies) adds no rule of its own.
    pub bucket: &'a str,
    /// A separate photo taken a moment apart.
    pub moment: bool,
    /// The person ticked it (a moment copy is binned only when named in `chosen`).
    pub chosen: bool,
    /// Another copy was made the best, so the old best's files may go.
    pub new_best: bool,
}

/// `Ok` when Keep may bin `c`; else why it stays. Order matters: the stay bucket comes before
/// the moment check, so a stay copy is never binned even when ticked.
pub fn may_bin(c: Copy<'_>) -> Result<(), Left> {
    if c.bucket == "stay" {
        return Err(Left::Stay);
    }
    if c.moment {
        return if c.chosen { Ok(()) } else { Err(Left::Moment) };
    }
    if c.bucket == "keep" && !c.new_best {
        return Err(Left::KeptByPage);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bucket_and_flag() {
        let c = |bucket, moment, chosen, new_best| Copy { bucket, moment, chosen, new_best };
        // (copy, answer)
        let table = [
            (c("stay", false, false, false), Err(Left::Stay)),
            (c("stay", true, true, true), Err(Left::Stay)),
            (c("stay", false, true, true), Err(Left::Stay)),
            (c("keep", true, false, false), Err(Left::Moment)),
            (c("bin", true, false, false), Err(Left::Moment)),
            (c("keep", true, true, false), Ok(())),
            (c("keep", false, true, false), Err(Left::KeptByPage)),
            (c("keep", false, false, true), Ok(())),
            (c("bin", false, false, false), Ok(())),
            (c("", false, false, false), Ok(())),
        ];
        for (copy, want) in table {
            assert_eq!(may_bin(copy), want, "{copy:?}");
        }
    }
}

//! Card 547: what stays possible on a full disk.

use super::*;

/// Whether an error says that the disk, or somebody's share of it, is full.
pub(super) fn is_full(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
}

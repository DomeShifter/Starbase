//! Card 691: numbers typed in the pivot filter and shown in the status bar follow the Locale.

use crate::pivotpanel::passes;
use crate::testregion::{GERMANY, UK, US, region};

#[test]
fn a_pivot_filter_reads_a_typed_number_like_a_cell() {
    let _l = region(GERMANY).enter();
    assert!(passes(6, "3", "1,5"), "3 is greater than 1,5");
    assert!(!passes(6, "1", "1,5"));
    // The items are written with the Locale's marks too.
    assert!(passes(10, "2,5", "2,5"));
    assert!(passes(6, "1.234,5", "1000") && !passes(6, "1,2", "2"));
    // Typed in a cell "1.234" isn't a thousand; as an item it is one.
    assert!(passes(6, "1.234", "1000"));
    // Dates among the items are never read as numbers.
    assert!(!passes(6, "3.4.2026", "1"));
}

#[test]
fn a_decimal_point_and_thousands_commas_still_work() {
    for at in [UK, US] {
        let _l = region(at).enter();
        assert!(passes(6, "3", "1.5") && passes(6, "1,200", "1,000") && !passes(6, "1.2", "1.5"));
    }
}

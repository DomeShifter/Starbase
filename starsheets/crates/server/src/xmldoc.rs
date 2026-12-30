//! XML out of somebody's file, a Word, Excel or PowerPoint one say: the one place where the server parses it
//! (card 693). The text is looked at first, against limits no document comes near; what holds more counts as
//! damaged. `xmldoc_tests.rs` fails when another file parses by itself. (Photos reads the XML in and beside
//! pictures its own way, with its own limits: `photos/sidecar.rs`.)

use roxmltree::{Document, ParsingOptions};

use crate::photolink::{XmlLimits, odd_xml};

/// A document's XML has far less of each: Word nests some 30 deep, and names its namespaces again at each picture.
const LIMITS: XmlLimits = XmlLimits {
    attrs_per_element: 1_000,
    attrs: 4_000_000,
    depth: 256,
    ns_per_element: 100,
    ns: 50_000,
    lookups: 1_000_000_000,
    // The biggest sheet read, full of the shortest cells, has 8.9 million.
    marks: 12_000_000,
};

/// Elements, pieces of text and comments in one part: that sheet has 6.7 million.
const MAX_NODES: u32 = 8_000_000;

/// `text` as XML; `None` when it is damaged or holds more than a document does.
pub(crate) fn parse(text: &str) -> Option<Document<'_>> {
    parse_within(text, MAX_NODES)
}

/// [`parse`], for at most `nodes` elements, pieces of text and comments.
pub(crate) fn parse_within(text: &str, nodes: u32) -> Option<Document<'_>> {
    if odd_xml(text.as_bytes(), &LIMITS) {
        return None;
    }
    Document::parse_with_options(text, ParsingOptions { allow_dtd: false, nodes_limit: nodes, ..Default::default() }).ok()
}

#[cfg(test)]
#[path = "xmldoc_tests.rs"]
pub(crate) mod tests;

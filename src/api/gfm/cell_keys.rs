//! Which table cell references the GFM import writes inline.

use super::{authored_reference, decoded, node_source, outer_media};
use comrak::nodes::Node;

/// Which cell references are written inline, as 0.1 wrote them (carve#7422).
pub(super) struct CellKeys<'s> {
    /// The spelling of a pipe that a cell decoded from an escape.
    stand_in: Option<&'s str>,
    /// A cell reference spells its key with an escaped pipe.
    escaped: bool,
}

impl<'s> CellKeys<'s> {
    pub(super) fn of(
        root: Node<'_>,
        source: &str,
        starts: &[usize],
        stand_in: Option<&'s str>,
    ) -> Self {
        let mut cells = Self {
            stand_in,
            escaped: false,
        };
        cells.escaped = outer_media(root).any(|outer| {
            let pos = outer.node.data.borrow().sourcepos;
            outer.in_cell
                && node_source(source, starts, pos).is_some_and(|raw| cells.escaped_key(raw))
        });
        cells
    }

    /// A key with a pipe the cell decodes before the reference resolves.
    fn escaped_key(&self, raw: &str) -> bool {
        authored_reference(raw).is_some_and(|(key, _)| {
            key.contains("\\|") || self.stand_in.is_some_and(|s| key.contains(s))
        })
    }

    /// That key, or next to it a key that decodes to a pipe, which a cell can
    /// only spell escaped (carve-js `withTableMedia`).
    pub(super) fn inline(&self, raw: &str) -> bool {
        (raw.starts_with("[^") && raw.to_ascii_lowercase().contains("%7c"))
            || self.escaped_key(raw)
            || self.escaped
                && authored_reference(raw)
                    .is_some_and(|(key, _)| super::percent_decode(&decoded(key)).contains('|'))
    }
}

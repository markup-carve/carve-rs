//! C2-W-097 at a text boundary. Either spelling ends in a backslash, so the
//! following part can be written once before deciding whether to double it.

use super::{N, Writer, id, text};
use crate::write::node::is_break;

pub(super) struct TrailingBackslash {
    node: usize,
    offset: usize,
}

impl TrailingBackslash {
    pub(super) fn pending(w: &mut Writer<'_>, node: N<'_>, next: Option<N<'_>>) -> Option<Self> {
        let offset = text(node).strip_suffix('\\')?.len();
        if w.escapes_of(node).last() == Some(&offset) {
            return None;
        }
        let slash = Self {
            node: id(node),
            offset,
        };
        if next.is_none() || is_break(next) {
            slash.record(w);
            return None;
        }
        Some(slash)
    }

    fn record(&self, w: &mut Writer<'_>) {
        w.sp.escapes.entry(self.node).or_default().push(self.offset);
    }

    pub(super) fn finish(
        self,
        w: &mut Writer<'_>,
        flags: u32,
        out: &mut String,
        boundary: usize,
        start: usize,
    ) {
        // Inspect the part itself, but insert before comment spacing or a cell wrap.
        if out
            .as_bytes()
            .get(start)
            .is_some_and(|&c| c != b' ' && !c.is_ascii_punctuation())
        {
            return;
        }
        self.record(w);
        out.insert(boundary, '\\');
        if let Some(saved) = w
            .inline_spellings
            .as_mut()
            .and_then(|m| m.get_mut(&(self.node, flags)))
        {
            saved.push('\\');
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::api::{Carve, TreeReadOptions, WriteOptions, decode_tree};
    use crate::view::V;
    use crate::write::{INLINE_WRITES, Pool, inline::write_inline, node::children, state::Writer};

    #[test]
    fn nested_backslashes_preserve_the_loss_without_rewriting_each_subtree()
    -> Result<(), Box<dyn std::error::Error>> {
        for depth in [3, 6, 9, 12, 15] {
            let mut node =
                r#"{"type":"small_caps","children":[{"type":"text","value":"b"}]}"#.to_owned();
            for _ in 0..depth {
                node = format!(
                    r#"{{"type":"small_caps","children":[{{"type":"text","value":"a\\"}},{node}]}}"#
                );
            }
            let json = format!(
                r#"{{"type":"document","astVersion":"3.0","children":[{{"type":"paragraph","children":[{node}]}}]}}"#
            );
            let tree = decode_tree(&json, &TreeReadOptions::default())?;

            let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;

            assert_eq!(result.source, format!("{}b\n", "a\\".repeat(depth)));
            assert_eq!(result.diagnostics.len(), 1);
            assert_eq!(
                result.diagnostics.first().ok_or("missing loss")?.code,
                "structure-unspellable"
            );

            // Count a single inline pass separately from readback and repair rounds.
            let value = tree.value()?;
            let paragraph = children(V::Json(&value)).single().ok_or("paragraph")?;
            let outer = children(paragraph).single().ok_or("outer wrapper")?;
            let pool = Pool::new();
            let mut writer = Writer::new(&pool, false);
            let before = INLINE_WRITES.with(std::cell::Cell::get);
            let source = write_inline(&mut writer, outer, 0);
            let writes = INLINE_WRITES.with(std::cell::Cell::get) - before;
            assert_eq!(source, result.source.trim_end());
            assert_eq!(writes, 2 * (depth + 1), "one visit per wrapper and text");
        }
        Ok(())
    }
}

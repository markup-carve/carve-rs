//! C2-I-118, C2-W-088: a flat event count before ordered paragraph repairs.

use super::{GroupReads, Writer, children, node};
use crate::ast::NodeKind;
use crate::inline::{CounterPair, counter_pairs};
use crate::view::{Arr, V};
use crate::write::grammar::ch;

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SHORTCUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Pairs supplied by the intended tree, in authored byte offsets. An inline
/// kind the event counter cannot represent leaves the decision to the tree.
fn tree_pairs(paragraph: V<'_>) -> Option<Vec<CounterPair>> {
    if node::kind(paragraph) != NodeKind::Paragraph {
        return None;
    }
    let mut pairs = Vec::new();
    let mut pending: Vec<V<'_>> = children(paragraph).iter().collect();
    while let Some(item) = pending.pop() {
        let kind = node::kind(item);
        match kind {
            NodeKind::Link | NodeKind::Emphasis | NodeKind::Strong => {
                let (start, end) = node::span(item)?;
                pairs.push(CounterPair {
                    kind: match kind {
                        NodeKind::Link => "link",
                        NodeKind::Emphasis => "emphasis",
                        _ => "strong",
                    },
                    start,
                    end,
                    key: if kind == NodeKind::Link {
                        node::s(item, "key").map(str::to_owned)
                    } else {
                        None
                    },
                });
                pending.extend(children(item).iter());
            }
            NodeKind::Text if !node::text(item).contains('\n') => {}
            NodeKind::SoftBreak | NodeKind::HardBreak => {}
            _ => return None,
        }
    }
    pairs.sort_by_key(|p| (p.start, std::cmp::Reverse(p.end)));
    Some(pairs)
}

/// The hot path needs only the number of supported pairs. Exact equality of
/// the authored readback then checks all fields, positions and keys.
fn tree_pair_count(paragraph: V<'_>) -> Option<usize> {
    fn modeled_fields(item: V<'_>) -> bool {
        let fields: &[&str] = match node::kind(item) {
            NodeKind::Paragraph | NodeKind::Emphasis | NodeKind::Strong => {
                &["type", "children", "pos"]
            }
            NodeKind::Link => &["type", "children", "pos", "key", "namespace", "refForm"],
            NodeKind::Text => &["type", "value", "pos"],
            NodeKind::SoftBreak | NodeKind::HardBreak => &["type", "pos"],
            _ => return false,
        };
        let mut supported = true;
        item.each(&mut |name, _| supported &= fields.contains(&name));
        supported
    }
    fn count_children(parent: V<'_>, depth: usize) -> Option<usize> {
        if depth > crate::tables::INLINE_DEPTH {
            return None;
        }
        let mut count = 0;
        for item in children(parent) {
            if !modeled_fields(item) {
                return None;
            }
            match node::kind(item) {
                NodeKind::Link | NodeKind::Emphasis | NodeKind::Strong => {
                    // C2-W-075 chooses full and shortcut reference spellings
                    // after the kind rounds.
                    if node::kind(item) == NodeKind::Link
                        && node::s(item, "refForm") != Some("collapsed")
                    {
                        return None;
                    }
                    node::span(item)?;
                    count += 1 + count_children(item, depth + 1)?;
                }
                NodeKind::Text if !node::text(item).contains('\n') => {}
                NodeKind::SoftBreak | NodeKind::HardBreak => {}
                _ => return None,
            }
        }
        Some(count)
    }
    (node::kind(paragraph) == NodeKind::Paragraph && modeled_fields(paragraph))
        .then(|| count_children(paragraph, 0))
        .flatten()
}

fn simple_authored(source: &str) -> bool {
    !source.starts_with([' ', '\n', '\u{feff}'])
        && source.ends_with('\n')
        && !source.ends_with("\n\n")
        // Braced inline forms have their own C2-W-069 canonical choice. A
        // readback alone cannot certify their authored spelling as canonical.
        && !source.contains(ch::LBRACE)
        && !source.bytes().any(|b| matches!(b, b'\\' | b'\r' | b'\t'))
        && !source.as_bytes().windows(2).any(|pair| pair == b" \n")
}

fn eligible_group(w: &Writer<'_>, doc: V<'_>, group: Arr<'_>, first: bool) -> bool {
    first
        && children(doc).len() == 1
        && group.len() == 1
        && w.facts.is_some()
        && w.link_keys.is_empty()
        && w.abbreviations.is_empty()
        && w.extensions.is_empty()
        && !w.blank_first
}

fn missing_pair_events(w: &Writer<'_>, paragraph: V<'_>, read_paragraph: V<'_>) -> bool {
    let Some(wanted) = tree_pair_count(paragraph) else {
        return false;
    };
    // The JS planner declines these spellings for a leading bracket or the
    // inline depth cap. No content-specific line text or count is tested.
    if !w.lines.iter().any(|line| line.starts_with(ch::LBRACKET))
        && wanted < crate::tables::INLINE_DEPTH
    {
        return false;
    }
    let Some(got) = tree_pair_count(read_paragraph) else {
        return false;
    };
    if got >= wanted {
        return false;
    }
    // A key or alignment difference leaves the decision to tree repair.
    let Some(events) = counter_pairs(&w.lines) else {
        return false;
    };
    tree_pairs(read_paragraph).is_some_and(|pairs| events == pairs && events.len() == got)
}

/// Settle one authored paragraph with a full readback when its first write
/// lost a settled pair. Every failed or unsupported decision uses the rounds.
pub(super) fn authored_capped_paragraph(
    w: &mut Writer<'_>,
    doc: V<'_>,
    group: Arr<'_>,
    parsed: V<'_>,
    first: bool,
    reads: GroupReads<'_>,
) -> Option<Vec<String>> {
    #[cfg(test)]
    if DISABLED.with(std::cell::Cell::get) {
        return None;
    }
    if !eligible_group(w, doc, group, first) {
        return None;
    }
    let paragraph = group.first()?;
    let authored = w.authored.as_deref().filter(|s| simple_authored(s))?;
    let read_paragraph = children(parsed).first()?;
    if !missing_pair_events(w, paragraph, read_paragraph) {
        return None;
    }
    let source = authored.to_owned();
    let authored_lines: Vec<String> = source[..source.len() - 1]
        .split('\n')
        .map(str::to_owned)
        .collect();
    if !reads.read(w, source.clone(), |_, parsed| {
        children(parsed).len() == 1
            && children(parsed)
                .first()
                .is_some_and(|read| node::trees_equal(paragraph, read))
    }) {
        return None;
    }
    #[cfg(test)]
    SHORTCUTS.with(|count| count.set(count.get() + 1));
    Some(authored_lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Carve;

    type FormatResult = (String, Vec<String>, usize, usize);

    fn format_with_shortcut(
        source: &str,
        disabled: bool,
    ) -> Result<FormatResult, Box<dyn std::error::Error>> {
        DISABLED.with(|flag| flag.set(disabled));
        let before = SHORTCUTS.with(std::cell::Cell::get);
        let parsed = super::super::REPAIR_PARSES.with(std::cell::Cell::get);
        let result =
            Carve::new().format_with_diagnostics(source, &crate::api::FormatOptions::default());
        DISABLED.with(|flag| flag.set(false));
        let result = result?;
        let shortcuts = SHORTCUTS.with(std::cell::Cell::get) - before;
        let parses = super::super::REPAIR_PARSES.with(std::cell::Cell::get) - parsed;
        Ok((
            result.source,
            result
                .diagnostics
                .iter()
                .map(|d| format!("{}:{}", d.code, d.message))
                .collect(),
            shortcuts,
            parses,
        ))
    }

    #[test]
    fn missing_pairs_try_authored_before_ordered_repair() -> Result<(), Box<dyn std::error::Error>>
    {
        for copies in [300, 683, 1820] {
            let source = "[a *[a][]*[x]: /u\n".repeat(copies);
            let fast = format_with_shortcut(&source, false)?;
            let ordered = format_with_shortcut(&source, true)?;
            assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1), "{copies}");
            assert_eq!(fast.0, source, "{copies}");
            assert_eq!(fast.2, 1, "{copies}: shortcut count");
            assert!(fast.3 < ordered.3, "{copies}: parse count");
        }
        Ok(())
    }

    #[test]
    fn equal_pair_counts_and_source_near_misses_use_rounds()
    -> Result<(), Box<dyn std::error::Error>> {
        for copies in [113, 125, 227, 455, 910] {
            let source = "[a *[a][]*[x]: /u\n".repeat(copies);
            assert_eq!(format_with_shortcut(&source, false)?.2, 0, "{copies}");
        }
        for prefix in ["\n", "  ", "\u{feff}"] {
            let source = format!("{prefix}{}", "[a *[a][]*[x]: /u\n".repeat(300));
            let fast = format_with_shortcut(&source, false)?;
            let ordered = format_with_shortcut(&source, true)?;
            assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1), "{prefix:?}");
            assert_eq!(fast.2, 0, "{prefix:?}");
        }
        Ok(())
    }

    #[test]
    fn changed_reference_key_does_not_look_like_a_missing_pair()
    -> Result<(), Box<dyn std::error::Error>> {
        let unit = "[[[a *[a][]*[x]: /u\n";
        for copies in [124, 125, 126] {
            let source = unit.repeat(copies);
            let fast = format_with_shortcut(&source, false)?;
            let ordered = format_with_shortcut(&source, true)?;
            assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1), "{copies}");
            assert!(fast.2 == 0 || fast.0 == source, "{copies}");
        }
        for deleted in [0, 62, 124] {
            let source = (0..125)
                .filter(|&i| i != deleted)
                .map(|_| unit)
                .collect::<String>();
            let fast = format_with_shortcut(&source, false)?;
            let ordered = format_with_shortcut(&source, true)?;
            assert_eq!(
                (&fast.0, &fast.1),
                (&ordered.0, &ordered.1),
                "deleted {deleted}"
            );
            assert!(fast.2 == 0 || fast.0 == source, "deleted {deleted}");
        }
        Ok(())
    }

    #[test]
    fn braced_edge_space_pairs_keep_the_canonical_repair() -> Result<(), Box<dyn std::error::Error>>
    {
        let unit = "{*{  *}{{*x*} {/{ /}{{/x/} {*{ *} {{*{x*} a *b* ";
        let source = format!("{}\n", unit.repeat(40).trim_end());
        let fast = format_with_shortcut(&source, false)?;
        let ordered = format_with_shortcut(&source, true)?;
        assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1));
        assert_eq!(fast.2, 0);
        Ok(())
    }

    #[test]
    fn full_references_past_the_cap_keep_the_ordered_spelling()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = "[a *[a][x]*[x]: /u\n".repeat(122);
        let fast = format_with_shortcut(&source, false)?;
        let ordered = format_with_shortcut(&source, true)?;
        assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1));
        assert_eq!(fast.2, 0);
        Ok(())
    }

    #[test]
    fn an_extra_reference_label_keeps_the_ordered_output() -> Result<(), Box<dyn std::error::Error>>
    {
        let source = "[a *[a][]*[x]: /u [x]: /u\n".repeat(300);
        let fast = format_with_shortcut(&source, false)?;
        let ordered = format_with_shortcut(&source, true)?;
        assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1));
        Ok(())
    }

    #[test]
    fn flat_events_keep_pair_kind_position_and_key() -> Result<(), Box<dyn std::error::Error>> {
        for unit in ["[a *[a][]*[x]: /u\n", "[[[a *[a][]*[x]: /u\n"] {
            for copies in [1, 124, 125, 126, 300] {
                let source = unit.repeat(copies);
                let lines: Vec<String> = source
                    .trim_end_matches('\n')
                    .split('\n')
                    .map(str::to_owned)
                    .collect();
                let err = |message| std::io::Error::other(message);
                let doc = super::super::parse_plain(&source)
                    .ok_or_else(|| err("source did not parse"))?;
                let paragraph = children(V::Json(&doc))
                    .first()
                    .ok_or_else(|| err("no paragraph"))?;
                let tree = tree_pairs(paragraph).ok_or_else(|| err("unsupported tree"))?;
                let events = counter_pairs(&lines).ok_or_else(|| err("unsupported events"))?;
                assert_eq!(events, tree, "{copies} copies of {unit:?}");
            }
        }
        Ok(())
    }
}

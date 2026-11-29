//! C2-I-118, C2-W-088: a flat event count before ordered paragraph repairs.

use super::{GroupReads, Writer, children, node};
#[cfg(test)]
use crate::inline::{CounterPair, counter_pairs};
use crate::view::{Arr, V};

#[cfg(test)]
thread_local! {
    static DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SHORTCUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Pairs supplied by the intended tree, in authored byte offsets. An inline
/// kind the event counter cannot represent leaves the decision to the tree.
#[cfg(test)]
fn tree_pairs(paragraph: V<'_>) -> Option<Vec<CounterPair>> {
    if node::ty(paragraph) != "paragraph" {
        return None;
    }
    let mut pairs = Vec::new();
    let mut pending: Vec<V<'_>> = children(paragraph).iter().collect();
    while let Some(item) = pending.pop() {
        let kind = node::ty(item);
        match kind {
            "link" | "emphasis" | "strong" => {
                let (start, end) = node::span(item)?;
                pairs.push(CounterPair {
                    kind: match kind {
                        "link" => "link",
                        "emphasis" => "emphasis",
                        _ => "strong",
                    },
                    start,
                    end,
                    key: if kind == "link" {
                        node::s(item, "key").map(str::to_owned)
                    } else {
                        None
                    },
                });
                pending.extend(children(item).iter());
            }
            "text" if !node::text(item).contains('\n') => {}
            "soft_break" | "hard_break" => {}
            _ => return None,
        }
    }
    pairs.sort_by_key(|p| (p.start, std::cmp::Reverse(p.end)));
    Some(pairs)
}

/// The hot path needs only the number of supported pairs. Exact equality of
/// the authored readback then checks all fields, positions and keys.
fn tree_pair_count(paragraph: V<'_>) -> Option<usize> {
    if node::ty(paragraph) != "paragraph" {
        return None;
    }
    let mut count = 0;
    let mut pending: Vec<V<'_>> = children(paragraph).iter().collect();
    while let Some(item) = pending.pop() {
        match node::ty(item) {
            "link" | "emphasis" | "strong" => {
                node::span(item)?;
                count += 1;
                pending.extend(children(item).iter());
            }
            "text" if !node::text(item).contains('\n') => {}
            "soft_break" | "hard_break" => {}
            _ => return None,
        }
    }
    Some(count)
}

fn simple_authored(source: &str) -> bool {
    !source.starts_with([' ', '\n', '\u{feff}'])
        && source.ends_with('\n')
        && !source.ends_with("\n\n")
        && !source.bytes().any(|b| matches!(b, b'\\' | b'\r' | b'\t'))
        && !source.as_bytes().windows(2).any(|pair| pair == b" \n")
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
    if !first
        || children(doc).len() != 1
        || group.len() != 1
        || w.facts.is_none()
        || !w.link_keys.is_empty()
        || !w.abbreviations.is_empty()
        || !w.extensions.is_empty()
        || w.blank_first
    {
        return None;
    }
    let Some(paragraph) = group.first() else {
        return None;
    };
    let Some(authored) = w.authored.as_deref().filter(|s| simple_authored(s)) else {
        return None;
    };
    let Some(wanted) = tree_pair_count(paragraph) else {
        return None;
    };
    // The JS planner declines these spellings for a leading bracket or the
    // inline depth cap. No content-specific line text or count is tested.
    if !w.lines.iter().any(|line| line.starts_with('[')) && wanted < crate::tables::INLINE_DEPTH {
        return None;
    }
    let Some(read_paragraph) = children(parsed).first() else {
        return None;
    };
    let Some(got) = tree_pair_count(read_paragraph) else {
        return None;
    };
    if got >= wanted {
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
    use crate::api::{Carve, WriteOptions};

    fn format_with_shortcut(source: &str, disabled: bool) -> (String, Vec<String>, usize, usize) {
        DISABLED.with(|flag| flag.set(disabled));
        let before = SHORTCUTS.with(std::cell::Cell::get);
        let parsed = super::super::REPAIR_PARSES.with(std::cell::Cell::get);
        let result = Carve::new()
            .format_with_diagnostics(source, &WriteOptions::default())
            .unwrap();
        DISABLED.with(|flag| flag.set(false));
        let shortcuts = SHORTCUTS.with(std::cell::Cell::get) - before;
        let parses = super::super::REPAIR_PARSES.with(std::cell::Cell::get) - parsed;
        (
            result.output,
            result
                .diagnostics
                .iter()
                .map(|d| format!("{}:{}", d.code, d.message))
                .collect(),
            shortcuts,
            parses,
        )
    }

    #[test]
    fn missing_pairs_try_authored_before_ordered_repair() {
        for copies in [300, 683, 1820] {
            let source = "[a *[a][]*[x]: /u\n".repeat(copies);
            let fast = format_with_shortcut(&source, false);
            let ordered = format_with_shortcut(&source, true);
            assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1), "{copies}");
            assert_eq!(fast.0, source, "{copies}");
            assert_eq!(fast.2, 1, "{copies}: shortcut count");
            assert!(fast.3 < ordered.3, "{copies}: parse count");
        }
    }

    #[test]
    fn equal_pair_counts_and_source_near_misses_use_rounds() {
        for copies in [125, 910] {
            let source = "[a *[a][]*[x]: /u\n".repeat(copies);
            assert_eq!(format_with_shortcut(&source, false).2, 0, "{copies}");
        }
        for prefix in ["\n", "  ", "\u{feff}"] {
            let source = format!("{prefix}{}", "[a *[a][]*[x]: /u\n".repeat(300));
            let fast = format_with_shortcut(&source, false);
            let ordered = format_with_shortcut(&source, true);
            assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1), "{prefix:?}");
            assert_eq!(fast.2, 0, "{prefix:?}");
        }
    }

    #[test]
    fn changed_reference_key_does_not_look_like_a_missing_pair() {
        let unit = "[[[a *[a][]*[x]: /u\n";
        for copies in [124, 125, 126] {
            let source = unit.repeat(copies);
            let fast = format_with_shortcut(&source, false);
            let ordered = format_with_shortcut(&source, true);
            assert_eq!((&fast.0, &fast.1), (&ordered.0, &ordered.1), "{copies}");
            assert_eq!(fast.2, 0, "{copies}");
        }
        for deleted in [0, 62, 124] {
            let source = (0..125)
                .filter(|&i| i != deleted)
                .map(|_| unit)
                .collect::<String>();
            let fast = format_with_shortcut(&source, false);
            let ordered = format_with_shortcut(&source, true);
            assert_eq!(
                (&fast.0, &fast.1),
                (&ordered.0, &ordered.1),
                "deleted {deleted}"
            );
            assert_eq!(fast.2, 0, "deleted {deleted}");
        }
    }

    #[test]
    fn flat_events_keep_pair_kind_position_and_key() {
        for unit in ["[a *[a][]*[x]: /u\n", "[[[a *[a][]*[x]: /u\n"] {
            for copies in [1, 124, 125, 126, 300] {
                let source = unit.repeat(copies);
                let lines: Vec<String> = source
                    .trim_end_matches('\n')
                    .split('\n')
                    .map(str::to_owned)
                    .collect();
                let doc = super::super::parse_plain(&source).expect("parsed source");
                let paragraph = children(V::Json(&doc)).first().expect("paragraph");
                let tree = tree_pairs(paragraph).expect("modeled pairs");
                let events = counter_pairs(&lines).expect("supported events");
                assert_eq!(events, tree, "{copies} copies of {unit:?}");
            }
        }
    }
}

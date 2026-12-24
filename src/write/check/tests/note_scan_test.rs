use super::super::Pool;
use super::super::state::Writer;
use super::*;
use crate::view::V;

fn asked(check: &Check<'_>) -> Vec<(usize, usize)> {
    check.escapes.iter().map(|&(n, at)| (id(n), at)).collect()
}

/// carve-rs#6207: a later node asks again only for the openers whose backslash a repair took out since.
#[test]
fn an_opener_is_asked_for_once_and_again_when_it_is_bare() {
    let texts = ["^[a", "b", "x^[c^[", "^[d"]
        .map(|value| serde_json::json!({"type": "text", "value": value}));
    let nodes = texts.each_ref().map(V::Json);
    let [first, _, third, last] = nodes;
    let behind = |end: usize| nodes.get(..end).unwrap_or_default();
    let pool = Pool::new();
    let writer = Writer::new(&pool, false);
    let mut check = Check::default();

    assert!(escape_text_note(&writer, &mut check, behind(3)));
    assert_eq!(
        asked(&check),
        [(id(first), 1), (id(third), 2), (id(third), 5)]
    );
    assert!(!escape_text_note(&writer, &mut check, behind(3)));

    for (node, byte) in [(third, 5), (first, 1)] {
        assert!(check.drop_escape(id(node), byte));
        mark(&mut check, node, byte, false);
    }
    // The text behind the shorter list waits for the longer one.
    assert!(escape_text_note(&writer, &mut check, behind(1)));
    assert_eq!(asked(&check), [(id(third), 2), (id(first), 1)]);
    assert!(escape_text_note(&writer, &mut check, &nodes));
    assert_eq!(
        asked(&check),
        [
            (id(third), 2),
            (id(first), 1),
            (id(third), 5),
            (id(last), 1)
        ]
    );
}

/// The nodes the scans read while a paragraph of `lines` lines is written from its tree.
fn nodes_read(lines: usize) -> usize {
    let src = "^[a\\] [^][] ^[x [^](u) [^a[b]]\n".repeat(lines);
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    let mut writer = Writer::new(&pool, false);
    writer.work_limit = usize::MAX;
    writer.work_cap = usize::MAX;
    let before = note_scan::NODES_READ.with(std::cell::Cell::get);
    super::super::write_document(&mut writer, V::Doc(&doc));
    note_scan::NODES_READ.with(std::cell::Cell::get) - before
}

/// carve-rs#6207: a nested list between two checks does not start the scan of the paragraph over.
#[test]
fn the_scan_of_a_long_paragraph_is_linear() {
    let [short, middle, long] = [40, 80, 160].map(nodes_read);
    assert!(short > 0);
    assert!(middle * 2 <= short * 5, "{short} {middle}");
    assert!(long * 2 <= middle * 5, "{middle} {long}");
}

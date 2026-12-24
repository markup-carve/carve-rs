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
    let texts: Vec<_> = ["^[a", "b", "x^[c^[", "^[d"]
        .iter()
        .map(|value| serde_json::json!({"type": "text", "value": value}))
        .collect();
    let nodes: Vec<V<'_>> = texts.iter().map(V::Json).collect();
    let at = |index: usize| id(nodes[index]);
    let pool = Pool::new();
    let writer = Writer::new(&pool, false);
    let mut check = Check::default();

    assert!(escape_text_note(&writer, &mut check, &nodes[..3]));
    assert_eq!(asked(&check), [(at(0), 1), (at(2), 2), (at(2), 5)]);
    assert!(!escape_text_note(&writer, &mut check, &nodes[..3]));

    for (index, byte) in [(2, 5), (0, 1)] {
        assert!(check.drop_escape(at(index), byte));
        mark(&mut check, nodes[index], byte, false);
    }
    // The text behind the shorter list waits for the longer one.
    assert!(escape_text_note(&writer, &mut check, &nodes[..1]));
    assert_eq!(asked(&check), [(at(2), 2), (at(0), 1)]);
    assert!(escape_text_note(&writer, &mut check, &nodes));
    assert_eq!(
        asked(&check),
        [(at(2), 2), (at(0), 1), (at(2), 5), (at(3), 1)]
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
    let counts = [40, 80, 160].map(nodes_read);
    assert!(counts[0] > 0, "{counts:?}");
    for pair in counts.windows(2) {
        assert!(pair[1] * 2 <= pair[0] * 5, "{counts:?}");
    }
}

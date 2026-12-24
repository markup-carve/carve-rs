use super::super::Pool;
use super::super::inline::write_content;
use super::*;

/// The node writes one map of a paragraph of `depth` nested superscripts makes.
fn map_writes(depth: usize) -> usize {
    source_map_writes(&format!("{}a{}\n", "{^".repeat(depth), "^}".repeat(depth)))
}

/// The node writes one map of the paragraph `src` makes, the write of its content not counted.
fn source_map_writes(src: &str) -> usize {
    let arena = crate::Arena::for_input(src);
    let doc =
        crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena).unwrap_or_default();
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    let para = children(V::Doc(&doc)).iter().next().unwrap_or(V::Doc(&doc));
    let kids = refs(children(para));
    let content = write_content(&mut w, &kids, 0);
    let before = super::super::INLINE_WRITES.with(std::cell::Cell::get);
    let mut map = unheld::WrittenMap::default();
    unheld::map_written(
        &mut w,
        para,
        &kids,
        &content,
        (0, content.len()),
        (0, 0),
        &mut map,
    );
    super::super::INLINE_WRITES.with(std::cell::Cell::get) - before
}

/// carve-rs#5718: each level of the map takes its spelling from the level above instead of writing its subtree
/// again, so a map writes every node once.
#[test]
fn a_map_writes_each_nested_node_once() {
    for depth in [1, 8, 60] {
        assert_eq!(map_writes(depth), depth + 1, "depth {depth}");
    }
    // Below the map's depth cap nothing is visited, so nothing past it is written again.
    assert_eq!(map_writes(100), 101);
}

/// carve-rs#6214: the content of a link is recorded with the flag of a bracket label, and the map asks for it by that
/// flag, so a nest of links writes no level again.
#[test]
fn a_map_writes_each_nested_link_once() {
    for depth in [1, 8, 60] {
        let nest = |open: &str| format!("{}a{}\n", open.repeat(depth), "](u)".repeat(depth));
        assert_eq!(source_map_writes(&nest("[")), depth + 1, "depth {depth}");
    }
}

/// carve-rs#6227: a brace at the end of the innermost link takes its spelling from the write too.
#[test]
fn a_map_writes_nested_links_around_a_brace_once() {
    for depth in [1, 8, 60] {
        let src = format!("*{}a{{{}*\n", "[".repeat(depth), "](u)".repeat(depth));
        assert_eq!(source_map_writes(&src), depth + 2, "depth {depth}");
    }
}

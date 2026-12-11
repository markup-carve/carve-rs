use super::super::Pool;
use super::super::inline::write_content;
use super::*;

/// The node writes one map of a paragraph of `depth` nested superscripts makes.
fn map_writes(depth: usize) -> usize {
    let src = format!("{}a{}\n", "{^".repeat(depth), "^}".repeat(depth));
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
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

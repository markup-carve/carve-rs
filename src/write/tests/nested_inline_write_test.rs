use super::*;

/// The inline buffers one write of a paragraph of `depth` nested superscripts makes.
fn buffers(depth: usize) -> usize {
    let src = format!("{}a{}\n", "{^".repeat(depth), "^}".repeat(depth));
    let arena = crate::Arena::for_input(&src);
    let doc = crate::parse_resolved_in(&src, &crate::RenderOptions::default(), &arena)
        .unwrap_or_default();
    let pool = Pool::new();
    let mut w = Writer::new(&pool, false);
    let before = INLINE_BUFFERS.with(std::cell::Cell::get);
    blocks::write_blocks(&mut w, children(V::Doc(&doc)), "", 0, false);
    assert_eq!(w.lines, [src.trim_end()]);
    INLINE_BUFFERS.with(std::cell::Cell::get) - before
}

#[test]
fn nested_marks_write_into_one_buffer() {
    assert_eq!(buffers(1), buffers(200));
}

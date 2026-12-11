use super::*;

#[test]
fn the_typed_walk_finds_the_caret_links_the_slot_walk_finds() {
    for (src, expected) in [
        ("^[\\] [^](u)\n", true),
        ("| a [\\^ b](u) | c |\n", true),
        ("> - x [\\^](u)\n", true),
        ("| a | b |\n^ cap [\\^](u)\n", true),
        ("[^a](u) [b](u) [^b][n]\n\n[n]: /x\n", false),
        (
            "{table aligns=left}\n```csv\nA,B\n^,x\n```\n^ Stock\n",
            false,
        ),
    ] {
        let arena = crate::Arena::for_input(src);
        let doc = crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena)
            .unwrap_or_default();
        let typed = holds_caret_link(V::Doc(&doc));
        let json = super::super::parse_plain(src).unwrap_or_default();
        assert_eq!(typed, holds_caret_link(V::Json(&json)), "{src:?}");
        assert_eq!(typed, expected, "{src:?}");
    }
}

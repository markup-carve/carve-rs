//! carve-rs#5119: an unclosed code fence ends when its list item ends.
use carve::api::{Carve, ImportFormat, ImportOptions, RenderOptions};

#[test]
fn code_fence_does_not_absorb_the_next_paragraph() {
    let host = Carve::new();
    let result = host
        .import_document(
            "- ```\n  code\nafter\n\n::: a\nx `` q\n:::\n` z `\n",
            &ImportOptions::new(ImportFormat::Djot),
        )
        .unwrap();
    assert_eq!(
        result.source,
        "- ```\n  code\n  ```\n\nafter\n\n::: a\nx ` q`\n:::\n\n` z `\n"
    );
    assert!(
        host.render_tree(&result.tree, &RenderOptions::default())
            .unwrap()
            .contains("</ul>\n<p>after</p>")
    );
}

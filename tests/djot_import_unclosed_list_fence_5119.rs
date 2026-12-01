//! carve-rs#5119: an unclosed code fence ends when its list item ends.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

#[test]
fn code_fence_does_not_absorb_the_next_paragraph() {
    let host = Carve::new();
    let result = host
        .import_from(
            "- ```\n  code\nafter\n\n::: a\nx `` q\n:::\n` z `\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    assert_eq!(
        result.source,
        "- ```\n  code\n  ```\n\nafter\n\n::: a\nx ` q`\n:::\n\n` z `\n"
    );
    assert!(
        host.render_tree(&result.tree, &Options::default())
            .unwrap()
            .contains("</ul>\n<p>after</p>")
    );
}

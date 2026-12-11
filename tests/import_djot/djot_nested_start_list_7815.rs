use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Djot))
        .expect("Djot import succeeds")
        .source
}

// carve#7815: djot.js 0.3.2 clears a blank line before an item that opens with a list.
#[test]
fn a_blank_before_a_nested_start_item_keeps_the_list_tight() {
    for (name, input, expected) in [
        (
            "a later sibling",
            "- a\n\n- - s\n- b\n",
            "- a\n- - s\n- b\n",
        ),
        (
            "a nested ordered list",
            "- a\n\n- 1. s\n- b\n",
            "- a\n- . s\n- b\n",
        ),
        (
            "a blank line after the nested item",
            "- a\n\n- - s\n\n- b\n",
            "- a\n- - s\n- b\n",
        ),
        (
            "a paragraph after the nested list",
            "- a\n\n- - s\n\n  p\n- b\n",
            "- a\n- - s\n\n  p\n- b\n",
        ),
        (
            "a nested definition list",
            "- a\n\n- : t\n\n    d\n- b\n",
            "- a\n- :: t\n  : d\n- b\n",
        ),
        ("the last item", "- a\n\n- - s\n", "- a\n- - s\n"),
        (
            "a quoted list",
            "> - a\n>\n> - - s\n> - b\n",
            "> - a\n> - - s\n> - b\n",
        ),
        (
            "a paragraph item after the nested item",
            "- a\n\n- - s\n\n- b\n\n- c\n",
            "- a\n\n- - s\n\n- b\n\n- c\n",
        ),
        (
            "a blank line inside the nested list",
            "- - s\n\n- b\n",
            "- - s\n- b\n",
        ),
        ("an empty item", "- x\n\n- \n", "- x\n\n- %%\n"),
    ] {
        assert_eq!(imported(input), expected, "{name}");
    }
}

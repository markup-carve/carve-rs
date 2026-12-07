use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn terminal_backslash_is_a_hard_break() {
    assert_eq!(imported("foo\\\n"), "foo\\\n");
    assert_eq!(imported("foo\\"), "foo\\\n");
}

#[test]
fn blank_before_empty_last_item_makes_each_list_loose() {
    for (input, expected) in [
        ("- x\n\n- \n", "- x\n\n- %%\n"),
        ("1. x\n\n2. \n", ". x\n\n. %%\n"),
        ("- [ ] x\n\n- [ ] \n", "- [ ] x\n\n- [ ] %%\n"),
    ] {
        assert_eq!(imported(input), expected, "{input:?}");
    }
}

#[test]
fn nested_list_item_blank_loosens_outer_list_only_with_a_later_sibling() {
    for (input, expected) in [
        ("- a\n\n- - s\n- b\n", "- a\n\n- - s\n\n- b\n"),
        ("- a\n\n- - s\n", "- a\n- - s\n"),
    ] {
        assert_eq!(imported(input), expected, "{input:?}");
    }
}

#[test]
fn paragraph_after_nested_heading_and_code_belongs_to_outer_item() {
    let input = "- - a\n  - # h\n    ```\n    x\n    ```\n  text\n";
    let expected = "- - a\n  - = h\n\n    ```\n    x\n    ```\n\n  text\n";
    assert_eq!(imported(input), expected);
}

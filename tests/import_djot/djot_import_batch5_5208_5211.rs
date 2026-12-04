//! carve-rs#5208, #5210, #5211: Djot block ownership follows djot.js columns.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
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
fn shifted_quote_marker_nests_the_list_5208() {
    let cases = [
        ("> - > a\n > - b\n", "> - > a\n>\n>   - b\n"),
        ("> - > a\n  > - b\n", "> - > a\n>\n>   - b\n"),
        ("> - > a\n> - b\n", "> - > a\n> - b\n"),
        ("> - a\n > - b\n", "> - a\n>   \\- b\n"),
        (" > - > a\n> - b\n", "> - > a\n> - b\n"),
        ("> - a\n>\t- b\n", "> - a\n> - b\n"),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

#[test]
fn note_marker_width_counts_utf16_units_5210() {
    assert_eq!(
        source("[^😀]: - [^b]: x\n        | a |\n\nr[^😀] r[^b]\n"),
        "[^😀]: - | a |\n\n[^b]: x\n\nr[^😀] r[^b]\n"
    );
    assert_eq!(
        source("[^éé]: - item text\n        | a |\n\nr[^éé]\n"),
        "[^éé]: - item text\n         \\| a |\n\nr[^éé]\n"
    );
}

#[test]
fn reference_destination_ends_at_its_indentation_5211() {
    let cases = [
        (
            "- one\n\n  [a]: /x\n  two\n\n[l][a]\n",
            "- one\n\n  two\n\n[l](/x)\n",
        ),
        ("- [a]: /x\n  two\n\n[l][a]\n", "- two\n\n[l](/x)\n"),
        ("[a]: /x\n two\n\n[l][a]\n", "[l](/xtwo)\n"),
        (
            "- one\n\n  [a]: /x\n   two\n\n[l][a]\n",
            "- one\n\n[l](/xtwo)\n",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(source(input), expected, "{input:?}");
    }
}

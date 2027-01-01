//! carve#8927: the Markdown export writes an empty destination in front of a title as `<>` (port of carve-js#7083).

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output
}

#[test]
fn writes_an_empty_destination_in_front_of_a_title() {
    for (source, expected) in [
        ("[x]( \"tip\")\n", "[x](<> \"tip\")\n"),
        ("a ![x]( \"tip\")\n", "a ![x](<> \"tip\")\n"),
        ("![x]( \"tip\")\n", "![x](<> \"tip\")\n"),
        ("[x](){title=\"tip\"}\n", "[x](<> \"tip\")\n"),
        ("[x](javascript:a \"tip\")\n", "[x](<> \"tip\")\n"),
        ("a ![x](javascript:a \"tip\")\n", "a ![x](<> \"tip\")\n"),
        (
            "<javascript:a>{title=\"tip\"}\n",
            "[javascript:a](<> \"tip\")\n",
        ),
        ("[x]( \"\")\n", "[x](<> \"\")\n"),
    ] {
        assert_eq!(markdown(source), expected, "{source}");
    }
}

#[test]
fn leaves_other_targets_as_they_are() {
    for (source, expected) in [
        ("[x]()\n", "[x]()\n"),
        ("a ![x]()\n", "a ![x]()\n"),
        ("[x](javascript:a)\n", "[x]()\n"),
        ("[x](/u \"tip\")\n", "[x](/u \"tip\")\n"),
    ] {
        assert_eq!(markdown(source), expected, "{source}");
    }
}

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn markdown(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let written = export::to_markdown(&tree, &ExportOptions::default()).unwrap();
    assert!(
        written.diagnostics.is_empty(),
        "{source:?}: {:?}",
        written.diagnostics
    );
    written.output
}

#[test]
fn writes_an_inline_note_as_a_reference_and_paragraph_definition() {
    assert_eq!(markdown("a^[n] b"), "a[^1] b\n\n[^1]: n\n");
}

#[test]
fn keeps_a_definition_from_a_converted_list_table() {
    let output = markdown("::: list-table\n- - a^[note]\n  - b\n:::");
    assert!(output.contains("a[^1]"), "{output}");
    assert!(output.contains("[^1]: note"), "{output}");
}

#[test]
fn keeps_distinct_definitions_from_two_converted_list_tables() {
    let output = markdown(
        "::: list-table\n- - a^[first]\n  - b\n:::\n\n::: list-table\n- - c^[second]\n  - d\n:::",
    );
    assert!(output.contains("[^1]: first"), "{output}");
    assert!(output.contains("[^2]: second"), "{output}");
}

#[test]
fn links_to_the_slug_of_a_heading_with_an_inline_note() {
    let tree = api::parse(
        "{#hi}\n# Head ^[note]\n\nSee </#hi>.",
        &ParseOptions::default(),
    )
    .unwrap();
    let output = export::to_markdown(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    assert!(output.contains("# Head [^1]"), "{output}");
    assert!(output.contains("](#head)"), "{output}");
}

#[test]
fn skips_keys_already_used_by_reference_definitions() {
    assert_eq!(
        markdown("a[^1] b^[inline]\n\n[^1]: reference"),
        "a[^1] b[^2]\n\n[^2]: inline\n[^1]: reference\n"
    );
    assert_eq!(
        markdown("a^[first] b^[second]\n\n[^2]: reserved"),
        "a[^1] b[^3]\n\n[^1]: first\n[^3]: second\n[^2]: reserved\n"
    );
}

#[test]
fn reserves_the_key_of_an_unresolved_reference() {
    assert_eq!(markdown("a^[n] b[^1]"), "a[^2] b\\[^1\\]\n\n[^2]: n\n");
}

#[test]
fn writes_two_inline_definitions_in_document_order() {
    assert_eq!(
        markdown("a^[one] b^[two]"),
        "a[^1] b[^2]\n\n[^1]: one\n[^2]: two\n"
    );
}

#[test]
fn keeps_emphasis_inside_the_definition() {
    assert_eq!(
        markdown("a^[an /emphasized/ note]"),
        "a[^1]\n\n[^1]: an *emphasized* note\n"
    );
}

#[test]
fn writes_an_inline_note_inside_a_reference_definition() {
    assert_eq!(
        markdown("a[^n]\n\n[^n]: outer ^[inner]"),
        "a[^n]\n\n[^n]: outer [^1]\n[^1]: inner\n"
    );
}

#[test]
fn keeps_definition_order_when_a_reference_definition_precedes_the_paragraph() {
    assert_eq!(
        markdown("[^n]: reference\n\na^[inline] b[^n]"),
        "a[^1] b[^n]\n\n[^n]: reference\n[^1]: inline\n"
    );
}

#[test]
fn writes_the_definition_of_a_note_in_a_container_title() {
    assert_eq!(
        markdown("::: note \"T *b ^[n *s*]*\"\nBody\n:::"),
        "**T b [^1]**\n\nBody\n\n[^1]: n **s**\n"
    );
}

#[test]
fn escapes_a_colon_after_a_note_at_a_line_start() {
    assert_eq!(markdown("^[d]: u"), "[^1]\\: u\n\n[^1]: d\n");
    assert_eq!(markdown("a\n^[d]: u"), "a\n[^1]\\: u\n\n[^1]: d\n");
    assert_eq!(markdown("a ^[d]: u"), "a [^1]: u\n\n[^1]: d\n");
    assert_eq!(
        markdown("b\n[^a]: u\n\n[^a]: x"),
        "b\n[^a]\\: u\n\n[^a]: x\n"
    );
    assert_eq!(
        markdown("a[^a]\n\n[^a]: ^[q]: u"),
        "a[^a]\n\n[^a]: [^1]\\: u\n[^1]: q\n"
    );
}

//! Complete fmt pins for 0.1.14 authored private-use sentinel matrix.
use carve::api::{Carve, FormatOptions};

fn output(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .expect("format")
}

// Sentinel 1. U+E003 in paragraph: authored sentinel survives.
#[test]
fn compat01_sentinel_1() {
    assert_eq!(output("text az here\n"), "text az here\n");
}

// Sentinel 2. U+E003 in code block: authored sentinel survives.
#[test]
fn compat01_sentinel_2() {
    assert_eq!(output("```\naz\n```\n"), "```\naz\n```\n");
}

// Sentinel 3. U+E003 in inline code: authored sentinel survives.
#[test]
fn compat01_sentinel_3() {
    assert_eq!(output("a `xy` b\n"), "a `xy` b\n");
}

// Sentinel 4. U+E003 in heading: authored sentinel survives.
#[test]
fn compat01_sentinel_4() {
    assert_eq!(output("# HX\n"), "= HX\n");
}

// Sentinel 5. U+E003 in list item: authored sentinel survives.
#[test]
fn compat01_sentinel_5() {
    assert_eq!(output("- itemx\n"), "- itemx\n");
}

// Sentinel 6. U+E003 in block quote: authored sentinel survives.
#[test]
fn compat01_sentinel_6() {
    assert_eq!(output("> quotedx\n"), "> quotedx\n");
}

// Sentinel 7. U+E003 in table cell: authored sentinel survives.
#[test]
fn compat01_sentinel_7() {
    assert_eq!(output("| ab | c |\n"), "| ab | c |\n");
}

// Sentinel 8. U+E003 in link text: authored sentinel survives.
#[test]
fn compat01_sentinel_8() {
    assert_eq!(output("[text](/u)\n"), "[text](/u)\n");
}

// Sentinel 9. U+E003 in link destination: authored sentinel survives.
#[test]
fn compat01_sentinel_9() {
    assert_eq!(output("[t](/uv)\n"), "[t](/uv)\n");
}

// Sentinel 10. U+E003 in image alt: authored sentinel survives.
#[test]
fn compat01_sentinel_10() {
    assert_eq!(output("![alt](/p.png)\n"), "![alt](/p.png)\n");
}

// Sentinel 11. U+E003 in emphasis: authored sentinel survives.
#[test]
fn compat01_sentinel_11() {
    assert_eq!(output("/emph/\n"), "/emph/\n");
}

// Sentinel 12. U+E003 in footnote body: authored sentinel survives.
#[test]
fn compat01_sentinel_12() {
    assert_eq!(
        output("[^a]: note\n\nsee[^a]\n"),
        "[^a]: note\n\nsee[^a]\n"
    );
}

// Sentinel 13. U+E003 in raw block: authored sentinel survives.
#[test]
fn compat01_sentinel_13() {
    assert_eq!(
        output("```=html\n<b>az</b>\n```\n"),
        "```=html\n<b>az</b>\n```\n"
    );
}

// Sentinel 14. U+E003 in div: authored sentinel survives.
#[test]
fn compat01_sentinel_14() {
    assert_eq!(output(":::\nbody\n:::\n"), ":::\nbody\n:::\n");
}

// Sentinel 15. U+E003 in attribute value: authored sentinel survives.
#[test]
fn compat01_sentinel_15() {
    let source = "{key=\"az\"}\ntext\n";
    assert_eq!(output(source), "{key=az}\ntext\n");
}

// Sentinel 16. U+E003 in definition list term: authored sentinel survives.
#[test]
fn compat01_sentinel_16() {
    assert_eq!(output(":: term\n:  def\n"), ":: term\n: def\n");
}

// Sentinel 17. U+E004 in paragraph: authored sentinel survives.
#[test]
fn compat01_sentinel_17() {
    assert_eq!(output("text az here\n"), "text az here\n");
}

// Sentinel 18. U+E004 in code block: authored sentinel survives.
#[test]
fn compat01_sentinel_18() {
    assert_eq!(output("```\naz\n```\n"), "```\naz\n```\n");
}

// Sentinel 19. U+E004 in inline code: authored sentinel survives.
#[test]
fn compat01_sentinel_19() {
    assert_eq!(output("a `xy` b\n"), "a `xy` b\n");
}

// Sentinel 20. U+E004 in heading: authored sentinel survives.
#[test]
fn compat01_sentinel_20() {
    assert_eq!(output("# HX\n"), "= HX\n");
}

// Sentinel 21. U+E004 in list item: authored sentinel survives.
#[test]
fn compat01_sentinel_21() {
    assert_eq!(output("- itemx\n"), "- itemx\n");
}

// Sentinel 22. U+E004 in block quote: authored sentinel survives.
#[test]
fn compat01_sentinel_22() {
    assert_eq!(output("> quotedx\n"), "> quotedx\n");
}

// Sentinel 23. U+E004 in table cell: authored sentinel survives.
#[test]
fn compat01_sentinel_23() {
    assert_eq!(output("| ab | c |\n"), "| ab | c |\n");
}

// Sentinel 24. U+E004 in link text: authored sentinel survives.
#[test]
fn compat01_sentinel_24() {
    assert_eq!(output("[text](/u)\n"), "[text](/u)\n");
}

// Sentinel 25. U+E004 in link destination: authored sentinel survives.
#[test]
fn compat01_sentinel_25() {
    assert_eq!(output("[t](/uv)\n"), "[t](/uv)\n");
}

// Sentinel 26. U+E004 in image alt: authored sentinel survives.
#[test]
fn compat01_sentinel_26() {
    assert_eq!(output("![alt](/p.png)\n"), "![alt](/p.png)\n");
}

// Sentinel 27. U+E004 in emphasis: authored sentinel survives.
#[test]
fn compat01_sentinel_27() {
    assert_eq!(output("/emph/\n"), "/emph/\n");
}

// Sentinel 28. U+E004 in footnote body: authored sentinel survives.
#[test]
fn compat01_sentinel_28() {
    assert_eq!(
        output("[^a]: note\n\nsee[^a]\n"),
        "[^a]: note\n\nsee[^a]\n"
    );
}

// Sentinel 29. U+E004 in raw block: authored sentinel survives.
#[test]
fn compat01_sentinel_29() {
    assert_eq!(
        output("```=html\n<b>az</b>\n```\n"),
        "```=html\n<b>az</b>\n```\n"
    );
}

// Sentinel 30. U+E004 in div: authored sentinel survives.
#[test]
fn compat01_sentinel_30() {
    assert_eq!(output(":::\nbody\n:::\n"), ":::\nbody\n:::\n");
}

// Sentinel 31. U+E004 in attribute value: authored sentinel survives.
#[test]
fn compat01_sentinel_31() {
    let source = "{key=\"az\"}\ntext\n";
    assert_eq!(output(source), "{key=az}\ntext\n");
}

// Sentinel 32. U+E004 in definition list term: authored sentinel survives.
#[test]
fn compat01_sentinel_32() {
    assert_eq!(output(":: term\n:  def\n"), ":: term\n: def\n");
}

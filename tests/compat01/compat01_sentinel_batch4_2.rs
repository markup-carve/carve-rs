//! Complete fmt pins for 0.1.14 authored private-use sentinel matrix.
use carve::api::{Carve, FormatOptions};

fn output(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .expect("format")
}

// Sentinel 33. U+E011 in paragraph: authored sentinel survives.
#[test]
fn compat01_sentinel_33() {
    assert_eq!(output("text az here\n"), "text az here\n");
}

// Sentinel 34. U+E011 in code block: authored sentinel survives.
#[test]
fn compat01_sentinel_34() {
    assert_eq!(output("```\naz\n```\n"), "```\naz\n```\n");
}

// Sentinel 35. U+E011 in inline code: authored sentinel survives.
#[test]
fn compat01_sentinel_35() {
    assert_eq!(output("a `xy` b\n"), "a `xy` b\n");
}

// Sentinel 36. U+E011 in heading: authored sentinel survives.
#[test]
fn compat01_sentinel_36() {
    assert_eq!(output("# HX\n"), "= HX\n");
}

// Sentinel 37. U+E011 in list item: authored sentinel survives.
#[test]
fn compat01_sentinel_37() {
    assert_eq!(output("- itemx\n"), "- itemx\n");
}

// Sentinel 38. U+E011 in block quote: authored sentinel survives.
#[test]
fn compat01_sentinel_38() {
    assert_eq!(output("> quotedx\n"), "> quotedx\n");
}

// Sentinel 39. U+E011 in table cell: authored sentinel survives.
#[test]
fn compat01_sentinel_39() {
    assert_eq!(output("| ab | c |\n"), "| ab | c |\n");
}

// Sentinel 40. U+E011 in link text: authored sentinel survives.
#[test]
fn compat01_sentinel_40() {
    assert_eq!(output("[text](/u)\n"), "[text](/u)\n");
}

// Sentinel 41. U+E011 in link destination: authored sentinel survives.
#[test]
fn compat01_sentinel_41() {
    assert_eq!(output("[t](/uv)\n"), "[t](/uv)\n");
}

// Sentinel 42. U+E011 in image alt: authored sentinel survives.
#[test]
fn compat01_sentinel_42() {
    assert_eq!(output("![alt](/p.png)\n"), "![alt](/p.png)\n");
}

// Sentinel 43. U+E011 in emphasis: authored sentinel survives.
#[test]
fn compat01_sentinel_43() {
    assert_eq!(output("/emph/\n"), "/emph/\n");
}

// Sentinel 44. U+E011 in footnote body: authored sentinel survives.
#[test]
fn compat01_sentinel_44() {
    assert_eq!(
        output("[^a]: note\n\nsee[^a]\n"),
        "[^a]: note\n\nsee[^a]\n"
    );
}

// Sentinel 45. U+E011 in raw block: authored sentinel survives.
#[test]
fn compat01_sentinel_45() {
    assert_eq!(
        output("```=html\n<b>az</b>\n```\n"),
        "```=html\n<b>az</b>\n```\n"
    );
}

// Sentinel 46. U+E011 in div: authored sentinel survives.
#[test]
fn compat01_sentinel_46() {
    assert_eq!(output(":::\nbody\n:::\n"), ":::\nbody\n:::\n");
}

// Sentinel 47. U+E011 in attribute value: authored sentinel survives.
#[test]
fn compat01_sentinel_47() {
    let source = "{key=\"az\"}\ntext\n";
    assert_eq!(output(source), "{key=az}\ntext\n");
}

// Sentinel 48. U+E011 in definition list term: authored sentinel survives.
#[test]
fn compat01_sentinel_48() {
    assert_eq!(output(":: term\n:  def\n"), ":: term\n: def\n");
}

// Sentinel 49. U+E012 in paragraph: authored sentinel survives.
#[test]
fn compat01_sentinel_49() {
    assert_eq!(output("text az here\n"), "text az here\n");
}

// Sentinel 50. U+E012 in code block: authored sentinel survives.
#[test]
fn compat01_sentinel_50() {
    assert_eq!(output("```\naz\n```\n"), "```\naz\n```\n");
}

// Sentinel 51. U+E012 in inline code: authored sentinel survives.
#[test]
fn compat01_sentinel_51() {
    assert_eq!(output("a `xy` b\n"), "a `xy` b\n");
}

// Sentinel 52. U+E012 in heading: authored sentinel survives.
#[test]
fn compat01_sentinel_52() {
    assert_eq!(output("# HX\n"), "= HX\n");
}

// Sentinel 53. U+E012 in list item: authored sentinel survives.
#[test]
fn compat01_sentinel_53() {
    assert_eq!(output("- itemx\n"), "- itemx\n");
}

// Sentinel 54. U+E012 in block quote: authored sentinel survives.
#[test]
fn compat01_sentinel_54() {
    assert_eq!(output("> quotedx\n"), "> quotedx\n");
}

// Sentinel 55. U+E012 in table cell: authored sentinel survives.
#[test]
fn compat01_sentinel_55() {
    assert_eq!(output("| ab | c |\n"), "| ab | c |\n");
}

// Sentinel 56. U+E012 in link text: authored sentinel survives.
#[test]
fn compat01_sentinel_56() {
    assert_eq!(output("[text](/u)\n"), "[text](/u)\n");
}

// Sentinel 57. U+E012 in link destination: authored sentinel survives.
#[test]
fn compat01_sentinel_57() {
    assert_eq!(output("[t](/uv)\n"), "[t](/uv)\n");
}

// Sentinel 58. U+E012 in image alt: authored sentinel survives.
#[test]
fn compat01_sentinel_58() {
    assert_eq!(output("![alt](/p.png)\n"), "![alt](/p.png)\n");
}

// Sentinel 59. U+E012 in emphasis: authored sentinel survives.
#[test]
fn compat01_sentinel_59() {
    assert_eq!(output("/emph/\n"), "/emph/\n");
}

// Sentinel 60. U+E012 in footnote body: authored sentinel survives.
#[test]
fn compat01_sentinel_60() {
    assert_eq!(
        output("[^a]: note\n\nsee[^a]\n"),
        "[^a]: note\n\nsee[^a]\n"
    );
}

// Sentinel 61. U+E012 in raw block: authored sentinel survives.
#[test]
fn compat01_sentinel_61() {
    assert_eq!(
        output("```=html\n<b>az</b>\n```\n"),
        "```=html\n<b>az</b>\n```\n"
    );
}

// Sentinel 62. U+E012 in div: authored sentinel survives.
#[test]
fn compat01_sentinel_62() {
    assert_eq!(output(":::\nbody\n:::\n"), ":::\nbody\n:::\n");
}

// Sentinel 63. U+E012 in attribute value: authored sentinel survives.
#[test]
fn compat01_sentinel_63() {
    let source = "{key=\"az\"}\ntext\n";
    assert_eq!(output(source), "{key=az}\ntext\n");
}

// Sentinel 64. U+E012 in definition list term: authored sentinel survives.
#[test]
fn compat01_sentinel_64() {
    assert_eq!(output(":: term\n:  def\n"), ":: term\n: def\n");
}

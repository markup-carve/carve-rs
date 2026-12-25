//! Complete Markdown export pins for preserved trailing-hash headings.
use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

// Tagged 0.1.14 heading-hash row 0: exact Markdown target.
#[test]
fn compat01_heading_hash_0() {
    let tree = api::parse("# a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a \\##\n"
    );
}

// Tagged 0.1.14 heading-hash row 1: exact Markdown target.
#[test]
fn compat01_heading_hash_1() {
    let tree = api::parse("# a #\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a \\#\n"
    );
}

// Tagged 0.1.14 heading-hash row 2: exact Markdown target.
#[test]
fn compat01_heading_hash_2() {
    let tree = api::parse("# a ###\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a \\###\n"
    );
}

// Tagged 0.1.14 heading-hash row 3: exact Markdown target.
#[test]
fn compat01_heading_hash_3() {
    let tree = api::parse("# a ######\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a \\######\n"
    );
}

// Tagged 0.1.14 heading-hash row 4: exact Markdown target.
#[test]
fn compat01_heading_hash_4() {
    let tree = api::parse("# a #######\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a \\#######\n"
    );
}

// Tagged 0.1.14 heading-hash row 5: exact Markdown target.
#[test]
fn compat01_heading_hash_5() {
    let tree = api::parse("## a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "## a \\##\n"
    );
}

// Tagged 0.1.14 heading-hash row 6: exact Markdown target.
#[test]
fn compat01_heading_hash_6() {
    let tree = api::parse("# a ### b ###\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a ### b \\###\n"
    );
}

// Tagged 0.1.14 heading-hash row 7: exact Markdown target.
#[test]
fn compat01_heading_hash_7() {
    let tree = api::parse("\n- # a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "- # a \\##\n"
    );
}

// Tagged 0.1.14 heading-hash row 8: exact Markdown target.
#[test]
fn compat01_heading_hash_8() {
    let tree = api::parse("\n1. # a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "1. # a \\##\n"
    );
}

// Tagged 0.1.14 heading-hash row 9: exact Markdown target.
#[test]
fn compat01_heading_hash_9() {
    let tree = api::parse("\n> - # a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "> - # a \\##\n"
    );
}

// Tagged 0.1.14 heading-hash row 10: exact Markdown target.
#[test]
fn compat01_heading_hash_10() {
    let tree = api::parse("# a## \n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a##\n"
    );
}

// Tagged 0.1.14 heading-hash row 11: exact Markdown target.
#[test]
fn compat01_heading_hash_11() {
    let tree = api::parse("a # b\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "a # b\n"
    );
}

// Tagged 0.1.14 heading-hash row 12: exact Markdown target.
#[test]
fn compat01_heading_hash_12() {
    let tree = api::parse("# a\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "# a\n"
    );
}

// Tagged 0.1.14 heading-hash row 13: exact Markdown target.
#[test]
fn compat01_heading_hash_13() {
    let tree = api::parse("a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "a ##\n"
    );
}

// Tagged 0.1.14 heading-hash row 14: exact Markdown target.
#[test]
fn compat01_heading_hash_14() {
    let tree = api::parse("\n- a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "- a ##\n"
    );
}

// Tagged 0.1.14 heading-hash row 15: exact Markdown target.
#[test]
fn compat01_heading_hash_15() {
    let tree = api::parse("> a ##\n", &ParseOptions::default()).expect("parse");
    assert_eq!(
        export::to_markdown(&tree, &ExportOptions::default())
            .expect("markdown")
            .output,
        "> a ##\n"
    );
}

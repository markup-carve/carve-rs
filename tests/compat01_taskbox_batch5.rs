//! Complete source and HTML pins for preserved literal GFM task pairs.
use carve::api::{self, Carve, MarkdownImportOptions, RenderOptions};

fn check(markdown: &str, expected_html: &str, expected_source: Option<&str>) {
    let imported = Carve::new()
        .import_document(markdown, MarkdownImportOptions::default())
        .expect("import");
    assert_eq!(
        api::render(&imported.source, &RenderOptions::default()).expect("render"),
        expected_html
    );
    if let Some(expected_source) = expected_source {
        assert_eq!(imported.source, expected_source);
    }
}

// Tagged 0.1.14 literal task pair 6: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_6() {
    check(
        "- [\t] foo\n",
        "<ul>\n  <li>[\t] foo</li>\n</ul>",
        Some("- [\t] foo\n"),
    );
}

// Tagged 0.1.14 literal task pair 7: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_7() {
    check(
        "> - foo\n",
        "<blockquote>\n  <ul>\n    <li>foo</li>\n  </ul>\n</blockquote>",
        Some("> - foo\n"),
    );
}

// Tagged 0.1.14 literal task pair 8: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_8() {
    check(
        "> - a [ ] b\n",
        "<blockquote>\n  <ul>\n    <li>a [ ] b</li>\n  </ul>\n</blockquote>",
        Some("> - a [ ] b\n"),
    );
}

// Tagged 0.1.14 literal task pair 9: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_9() {
    check("1. [x] done\n", "<ol>\n  <li>[x] done</li>\n</ol>", None);
}

// Tagged 0.1.14 literal task pair 10: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_10() {
    check("- [-] foo\n", "<ul>\n  <li>[-] foo</li>\n</ul>", None);
}

// Tagged 0.1.14 literal task pair 11: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_11() {
    check("- [_] foo\n", "<ul>\n  <li>[_] foo</li>\n</ul>", None);
}

// Tagged 0.1.14 literal task pair 12: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_12() {
    check("- [!] foo\n", "<ul>\n  <li>[!] foo</li>\n</ul>", None);
}

// Tagged 0.1.14 literal task pair 13: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_13() {
    check("- [>] foo\n", "<ul>\n  <li>[&gt;] foo</li>\n</ul>", None);
}

// Tagged 0.1.14 literal task pair 14: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_14() {
    check("- [?] foo\n", "<ul>\n  <li>[?] foo</li>\n</ul>", None);
}

// Tagged 0.1.14 literal task pair 15: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_15() {
    check("- [/] foo\n", "<ul>\n  <li>[/] foo</li>\n</ul>", None);
}

// Tagged 0.1.14 literal task pair 16: exact HTML and unchanged source where applicable.
#[test]
fn compat01_taskbox_16() {
    check(
        "- [*] foo\n",
        "<ul>\n  <li>[*] foo</li>\n</ul>",
        Some("- [*] foo\n"),
    );
}

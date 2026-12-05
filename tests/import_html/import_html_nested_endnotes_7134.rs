//! carve#7134: a nested endnotes section moves to the end with a report and
//! writes no directive (C2-H-158, C2-M-082); a section in a heading section is
//! top-level (C2-H-026, carve#7140). Ported from carve-js#5880 and carve-js#5918.

use carve::api::{ImportOptions, import_document};

const NOTE: &str = r#"<section role="doc-endnotes"><ol><li id="fn1"><p>n</p></li></ol></section>"#;
const REF: &str = r##"<p>a<a id="fnref1" href="#fn1" role="doc-noteref"><sup>1</sup></a></p>"##;

fn import(html: &str) -> (String, Vec<String>) {
    let got = import_document(html, &ImportOptions::default()).expect("HTML import");
    let codes = got
        .diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect();
    (got.source, codes)
}

const REPAIRED: &str = "import-structure-repaired";

#[test]
fn reports_a_section_inside_a_div_with_a_paragraph_after_it() {
    let got = import(&format!("<div>{REF}{NOTE}</div><p>after</p>"));
    assert_eq!(
        got,
        (
            ":::\na[^1]\n:::\n\nafter\n\n[^1]: n\n".into(),
            vec![REPAIRED.into()]
        )
    );
}

#[test]
fn writes_no_nested_directive() {
    let got = import(&format!("<div>{REF}{NOTE}<p>x</p></div>"));
    assert_eq!(
        got,
        (
            ":::\na[^1]\n\nx\n:::\n\n[^1]: n\n".into(),
            vec![REPAIRED.into()]
        )
    );
}

#[test]
fn keeps_a_top_level_section_in_place_without_a_report() {
    let got = import(&format!("{REF}{NOTE}<p>z</p>"));
    assert_eq!(
        got,
        (
            "a[^1]\n\n::: footnotes\n\n:::\n\nz\n\n[^1]: n\n".into(),
            vec![]
        )
    );
    let full = import(&format!("<html><body>{REF}{NOTE}<p>z</p></body></html>"));
    assert!(full.1.is_empty(), "{:?}", full.1);
}

#[test]
fn keeps_the_directive_of_a_rendered_heading_section() {
    let rendered = concat!(
        "<section id=\"H\">\n  <h2>H</h2>\n",
        "  <p>a<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n",
        "  <section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n    <hr>\n    <ol>\n",
        "      <li id=\"fn1\">\n        <p>n<a href=\"#fnref1\" role=\"doc-backlink\" ",
        "aria-label=\"Back to reference\">\u{21a9}</a></p>\n      </li>\n    </ol>\n  </section>\n",
        "  <p>z</p>\n</section>\n",
    );
    let expected = "{#H}\n== H\n\na[^1]\n\n::: footnotes\n\n:::\n\nz\n\n[^1]: n\n";
    assert_eq!(import(rendered), (expected.into(), vec![]));
}

#[test]
fn reads_blocks_behind_the_heading_section_as_behind_the_notes() {
    let got = import(&format!(
        "<section id=\"H\"><h2>H</h2>{REF}{NOTE}</section><p>z</p>"
    ));
    let expected = "{#H}\n== H\n\na[^1]\n\n::: footnotes\n\n:::\n\nz\n\n[^1]: n\n";
    assert_eq!(got, (expected.into(), vec![]));
    let nested = import(&format!(
        "<section id=\"H\"><h2>H</h2>{REF}<section id=\"S\"><h3>S</h3>{NOTE}</section></section><p>z</p>"
    ));
    assert!(nested.1.is_empty(), "{:?}", nested.1);
}

#[test]
fn writes_no_directive_for_notes_that_end_the_document() {
    let got = import(&format!(
        "<section id=\"H\"><h2>H</h2>{REF}{NOTE}</section>"
    ));
    assert_eq!(got, ("{#H}\n== H\n\na[^1]\n\n[^1]: n\n".into(), vec![]));
}

#[test]
fn still_reports_a_section_in_a_container_block() {
    for html in [
        format!("<section id=\"H\"><h2>H</h2>{REF}<div>{NOTE}</div><p>z</p></section>"),
        format!(
            "<blockquote><section id=\"H\"><h2>H</h2>{REF}{NOTE}<p>z</p></section></blockquote>"
        ),
    ] {
        assert_eq!(import(&html).1, vec![REPAIRED.to_string()], "{html}");
    }
    let plain = import(&format!("<section>{REF}{NOTE}<p>z</p></section>"));
    assert!(plain.1.iter().any(|c| c == REPAIRED), "{:?}", plain.1);
}

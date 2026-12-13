//! carve#7059: GFM import construct assessments, ported from
//! carve-php 0.1.18 `tests/MarkdownImportDestinationDivergencesTest.php`, provider A2,
//! as carve-js `import/test/gfm-01-port.test.ts` states them.

use carve::api::{Carve, Entry, ImportFormat, ImportOptions};
use std::fmt::Write as _;

fn diagnostics(input: &str) -> (String, Vec<Entry>) {
    let imported = Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("import");
    (imported.source, imported.diagnostics)
}

fn fields(entry: &Entry) -> (String, usize, String, String, String) {
    let assessment = entry.assessment.as_ref().expect("assessment");
    (
        entry.code.to_string(),
        assessment.source_line,
        assessment.fidelity.as_str().to_string(),
        entry.severity.as_str().to_string(),
        assessment.confidence.as_str().to_string(),
    )
}

fn with_code<'e>(entries: &'e [Entry], code: &str) -> Vec<&'e Entry> {
    entries.iter().filter(|e| e.code == code).collect()
}

fn owned(
    code: &str,
    line: usize,
    fidelity: &str,
    severity: &str,
    confidence: &str,
) -> (String, usize, String, String, String) {
    (
        code.into(),
        line,
        fidelity.into(),
        severity.into(),
        confidence.into(),
    )
}

#[test]
fn reports_an_autolink_assessment() {
    let (_, entries) = diagnostics("<https://e.com/a\\b>");
    let found: Vec<_> = entries.iter().map(fields).collect();
    assert_eq!(
        found,
        [
            owned("markdown-paragraph", 1, "preserved", "info", "exact"),
            owned("markdown-autolink", 1, "normalized", "info", "exact"),
        ]
    );
}

#[test]
fn setext_below_reference_definitions_uses_micromark_token_start() {
    let cases = [
        ("[foo]: /url\nbar\n===\n[foo]", 1),
        ("[foo]: /url\n\nbar\n===\n[foo]", 3),
        ("[a]: /u\n[b]: /v\nbar\n===\n[a]", 1),
        ("> [a]: /u\n> bar\n> ===\n> [a]", 1),
        ("[x]: /u\n# a\nbar\n===", 3),
        ("- [x]: /u\n    ---\na\n  ===", 3),
        ("[x]: /u\n  bar\n  ===", 1),
        ("> [x]: /u\n> \n> bar\n> ===", 3),
        ("[x]: /u\n> bar\n> ===", 2),
        ("- [x]: /u\n- bar\n  ===", 2),
        ("- > [x]: /u\n  > bar\n  > ===", 1),
        ("[x]: /u\n---\nbar\n===", 3),
        ("[x]: /u\n- bar\n  ===", 2),
        ("> [x]: /u\na\n> bar\n> ===", 1),
        ("[x]: /u\n[^n]: heading\n    ===\n\n[^n]", 2),
        ("[x]: /u\n[^n]:\n    heading\n    ===\n\n[^n]", 3),
        ("[x]: /u\n-\nfoo\n===", 2),
        ("[x]: /u\n--\nfoo\n===", 2),
        ("[x]: /u\n    ---\nfoo\n===", 1),
        ("[x]: /u\n  ---\nfoo\n===", 3),
        ("[x]: /u\n\t---\nfoo\n===", 1),
        ("> [x]: /u\n> -\n> foo\n> ===", 2),
        ("> [x]: /u\n> ---\n> foo\n> ===", 3),
    ];
    for (input, line) in cases {
        check_setext_line(input, line);
    }
}

fn check_setext_line(input: &str, expected: usize) {
    let (_, entries) = diagnostics(input);
    let heading = with_code(&entries, "markdown-setext-heading");
    assert_eq!(heading.len(), 1, "{input:?}");
    assert_eq!(fields(heading[0]).1, expected, "{input:?}");
}

#[test]
fn generated_setext_definition_positions_match_micromark() {
    for i in 0..1000 {
        let count = 1 + i % 3;
        let blank = (i / 3) % 2 == 1;
        let marker = if (i / 6) % 2 == 1 { "---" } else { "===" };
        let prefix = if (i / 12) % 2 == 1 {
            if (i / 96) % 2 == 1 { ">  " } else { "> " }
        } else {
            ""
        };
        let lead = if (i / 24) % 2 == 1 { "intro\n\n" } else { "" };
        let intervening = (i / 48) % 2 == 1;
        let heading_pad = if (i / 192) % 2 == 1 { "  " } else { "" };
        let mut input = lead.to_owned();
        for j in 0..count {
            writeln!(&mut input, "{prefix}[k{i}_{j}]: /u{j}").expect("string write");
        }
        if blank {
            if prefix.starts_with('>') && (i / 384) % 2 == 1 {
                writeln!(&mut input, "{prefix}").expect("string write");
            } else {
                input.push('\n');
            }
        }
        if intervening {
            writeln!(&mut input, "{prefix}# separate").expect("string write");
        }
        write!(
            &mut input,
            "{prefix}{heading_pad}heading {i}\n{prefix}{heading_pad}{marker}\n{prefix}[k{i}_0]"
        )
        .expect("string write");
        let expected = usize::from(!lead.is_empty()) * 2
            + if intervening {
                count + usize::from(blank) + 2
            } else if blank {
                count + 2
            } else {
                1
            };
        check_setext_line(&input, expected);
    }
}

#[test]
fn reports_construct_assessments_on_their_channel() {
    let (_, entries) = diagnostics("[l](/u) *e*\n");
    let found: Vec<_> = entries.iter().map(fields).collect();
    assert_eq!(
        found,
        [
            owned("markdown-paragraph", 1, "preserved", "info", "exact"),
            owned("markdown-link", 1, "preserved", "info", "exact"),
            owned("markdown-emphasis", 1, "preserved", "info", "exact"),
        ]
    );
    assert!(entries.iter().all(|e| e.channel == "import-assessment"));
}

#[test]
fn drops_denied_reference_definitions() {
    let (source, entries) = diagnostics("[x][r] [y][r]\n\n[r]: javascript:x");
    assert_eq!(source, "x y\n");
    let definitions: Vec<_> = with_code(&entries, "markdown-definition")
        .into_iter()
        .map(fields)
        .collect();
    assert_eq!(
        definitions,
        [owned(
            "markdown-definition",
            3,
            "dropped",
            "warning",
            "exact"
        )]
    );
    let (_, escaped) = diagnostics("[x][r]\n\n[r]: jav&#97;script:x");
    let definitions: Vec<_> = with_code(&escaped, "markdown-definition")
        .into_iter()
        .map(fields)
        .collect();
    assert_eq!(
        definitions,
        [owned(
            "markdown-definition",
            3,
            "dropped",
            "warning",
            "exact"
        )]
    );
}

#[test]
fn degrades_constructs_the_writer_or_the_policy_lost() {
    let (_, field_loss) = diagnostics("````;\n````\n");
    let code = fields(with_code(&field_loss, "markdown-code-fenced")[0]);
    assert_eq!(
        code,
        owned("markdown-code-fenced", 1, "degraded", "warning", "inferred")
    );
    let (_, nested) = diagnostics("![a *b*](x)");
    let emphasis = fields(with_code(&nested, "markdown-emphasis")[0]);
    assert_eq!(
        emphasis,
        owned("markdown-emphasis", 1, "degraded", "warning", "inferred")
    );
    let (_, denied_image) = diagnostics("![](data:x)");
    let paragraph = fields(with_code(&denied_image, "markdown-paragraph")[0]);
    assert_eq!(
        paragraph,
        owned("markdown-paragraph", 1, "degraded", "warning", "inferred")
    );
    let fidelity = |input: &str, code: &str| -> Vec<String> {
        let (_, entries) = diagnostics(input);
        with_code(&entries, code)
            .into_iter()
            .map(|e| fields(e).2)
            .collect()
    };
    assert_eq!(
        fidelity("![a](x)\n\ntext", "markdown-paragraph"),
        ["preserved", "preserved"]
    );
    assert_eq!(
        fidelity("![a](x)\n\n[b](javascript:x)", "markdown-paragraph"),
        ["preserved", "degraded"]
    );
    let links = "[ok](https://e.com)\n\n[bad](javascript:x)";
    assert_eq!(fidelity(links, "markdown-link"), ["preserved", "degraded"]);
    assert_eq!(
        fidelity(links, "markdown-paragraph"),
        ["preserved", "degraded"]
    );
}

#[test]
fn maps_recovered_lines_and_alerts_to_their_source() {
    let (_, lone_cr) = diagnostics("first\r[a](<a\\\nb>)");
    assert!(with_code(&lone_cr, "markdown-link").is_empty());
    let (_, alert) = diagnostics("> [!NOTE]\n> text\n");
    let quote = fields(with_code(&alert, "markdown-block-quote")[0]);
    assert_eq!(
        quote,
        owned("markdown-block-quote", 1, "preserved", "info", "exact")
    );
}

#[test]
fn assesses_unused_footnote_definitions() {
    let (_, entries) = diagnostics("[^1]: [*e* l](/u)\n\n<div>\nx\n</div>\n");
    let codes: Vec<_> = entries
        .iter()
        .map(|e| (e.code.as_str(), fields(e).1))
        .collect();
    assert_eq!(
        codes,
        [
            ("markdown-gfm-footnote-definition", 1),
            ("markdown-paragraph", 1),
            ("markdown-link", 1),
            ("markdown-emphasis", 1),
            ("markdown-html-flow", 3),
        ]
    );
}

#[test]
fn an_allowed_loss_still_degrades_its_construct() {
    let imported = Carve::new()
        .import_document("````;\n````\n", &{
            let mut value = ImportOptions::new(ImportFormat::Gfm);
            value.allow_losses = vec![carve::api::DiagnosticCode::FieldUnspellable];
            value
        })
        .expect("import");
    let found: Vec<_> = imported.diagnostics.iter().map(fields).collect();
    assert_eq!(
        found,
        [owned(
            "markdown-code-fenced",
            1,
            "degraded",
            "warning",
            "inferred"
        )]
    );
}

// carve-js with `math: true`: micromark reads a `$$` block as text math in a paragraph.
#[test]
fn assesses_a_math_block_as_text_math_in_a_paragraph() {
    let entries = Carve::new()
        .import_document("$$\nx\n$$\n", &{
            let mut value = ImportOptions::new(ImportFormat::Gfm);
            value.math = true;
            value
        })
        .expect("import")
        .diagnostics;
    let found: Vec<_> = entries.iter().map(fields).collect();
    assert_eq!(
        found,
        [
            owned("markdown-paragraph", 1, "preserved", "info", "exact"),
            owned("markdown-math-text", 1, "preserved", "info", "exact"),
        ]
    );
}

/// carve-rs#5394: an autolink beside an image is counted as the link it imports as.
#[test]
fn an_autolink_beside_an_image_is_not_degraded() {
    for input in [
        "![i](/u)\n\n<http://x.y>\n",
        "<http://x.y>\n\n![i](/u)\n",
        "![i](/u) <http://x.y> [l](/v)\n",
        "> ![i](/u)\n\n- <http://x.y>\n",
    ] {
        let (_, entries) = diagnostics(input);
        let degraded: Vec<_> = entries
            .iter()
            .filter(|e| e.assessment.is_some())
            .map(fields)
            .filter(|f| f.2 == "degraded")
            .collect();
        assert!(degraded.is_empty(), "{input:?}: {degraded:?}");
    }
    let (_, entries) = diagnostics("![i](/u)\n\n<http://x.y>\n");
    let found: Vec<_> = entries.iter().map(fields).collect();
    assert_eq!(
        found,
        [
            owned("markdown-paragraph", 1, "preserved", "info", "exact"),
            owned("markdown-image", 1, "preserved", "info", "exact"),
            owned("markdown-paragraph", 3, "preserved", "info", "exact"),
            owned("markdown-autolink", 3, "normalized", "info", "exact"),
        ]
    );
}

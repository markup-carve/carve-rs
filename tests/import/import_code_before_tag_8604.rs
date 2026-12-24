//! carve#8604: a code span glued to a raw span imports with a braced comment between them.
use carve::api::{self, Carve, DiagnosticChannel, ImportFormat, ImportOptions};

fn import(input: &str, format: ImportFormat, math: bool) -> api::Imported {
    let mut options = ImportOptions::new(format);
    options.math = math;
    Carve::new()
        .import_document(input, &options)
        .expect("import")
}

fn assert_clean(input: &str, format: ImportFormat, math: bool, source: &str) {
    let got = import(input, format, math);
    assert_eq!(got.source, source, "{format:?} {input:?}");
    let losses: Vec<_> = got
        .diagnostics
        .iter()
        .filter(|entry| entry.channel != DiagnosticChannel::ImportAssessment)
        .collect();
    assert!(losses.is_empty(), "{format:?} {input:?}: {losses:?}");
}

#[test]
fn the_reproduction_keeps_the_code_span_and_the_tag() {
    for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
        assert_clean(
            "Type: `number`<br>\nDefault: `1`\n",
            format,
            false,
            "Type: `number`{%%}`<br>`{=html}\nDefault: `1`\n",
        );
    }
}

#[test]
fn every_inline_place_parts_the_two_runs() {
    let cases = [
        ("`a`<br>`b`\n", "`a`{%%}`<br>`{=html}`b`\n"),
        ("*`a`<br>*\n", "/`a`{%%}`<br>`{=html}/\n"),
        ("[`a`<br>](u)\n", "[`a`{%%}`<br>`{=html}](u)\n"),
        ("`` `a` ``<br>\n", "`` `a` ``{%%}`<br>`{=html}\n"),
        ("`a`<!-- c -->`b`\n", "`a`{%%}`<!-- c -->`{=html}`b`\n"),
        (
            "| a |\n|-|\n| `a`<br>x |\n",
            "|= a |\n| `a`{%%}`<br>`{=html}x |\n",
        ),
        (
            "x[^1]\n\n[^1]: `a`<br>\n",
            "x[^1]\n\n[^1]: `a`{%%}`<br>`{=html}\n",
        ),
        // The other order and a mark between the two need no comment.
        ("<br>`a`\n", "`<br>`{=html}`a`\n"),
        ("*`a`*<br>\n", "/`a`/`<br>`{=html}\n"),
    ];
    for (input, source) in cases {
        assert_clean(input, ImportFormat::Gfm, false, source);
    }
}

#[test]
fn a_note_that_nobody_calls_parts_them_once() {
    let got = import("x\n\n[^1]: `a`<br>\n", ImportFormat::Gfm, false);
    assert!(
        got.source.contains("`a`{%%}`<br>`{=html}"),
        "{}",
        got.source
    );
}

#[test]
fn math_and_djot_runs_part_and_written_attributes_need_no_comment() {
    assert_clean(
        "$x$<br>\n",
        ImportFormat::Gfm,
        true,
        "$`x`{%%}`<br>`{=html}\n",
    );
    for (input, source) in [
        ("`a`{}`<br>`{=html}\n", "`a`{%%}`<br>`{=html}\n"),
        ("`a`{.k}`<br>`{=html}\n", "`a`{.k}`<br>`{=html}\n"),
        ("`a`{lang=en}`<br>`{=html}\n", "`a`{:en}`<br>`{=html}\n"),
        (
            "x[^1]\n\n[^1]: `a`{}`<br>`{=html}\n",
            "x[^1]\n\n[^1]: `a`{%%}`<br>`{=html}\n",
        ),
    ] {
        assert_clean(input, ImportFormat::Djot, false, source);
    }
}

#[test]
fn an_abbreviation_expansion_keeps_math_and_code_apart() {
    let got = import("A\n\n*[A]: $x$`c`&#9;\n", ImportFormat::Gfm, true);
    assert!(got.source.contains("$`x`{%%}`c`"), "{}", got.source);
}

/// carve-js#6813: a title is no `children` list.
#[test]
fn a_title_parts_the_two_runs() {
    let cases = [
        (
            "::: note\n{.admonition-title}\n`a`<br>\n\nbody\n:::\n",
            "::: note \"`a`{%%}`<br>`{=html}\"\nbody\n:::\n",
        ),
        (
            "::: note\n{.admonition-title}\n**`a`<br>**\n\nbody\n:::\n",
            "::: note \"*`a`{%%}`<br>`{=html}*\"\nbody\n:::\n",
        ),
    ];
    let mut options = ImportOptions::new(ImportFormat::Gfm);
    options.dialect.fenced_divs = true;
    options.dialect.attributes = true;
    for (input, source) in cases {
        let got = Carve::new()
            .import_document(input, &options)
            .expect("import");
        assert_eq!(got.source, source, "{input:?}");
        assert!(
            got.diagnostics
                .iter()
                .all(|entry| entry.channel == DiagnosticChannel::ImportAssessment),
            "{input:?}"
        );
    }
}

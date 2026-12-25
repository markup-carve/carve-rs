use carve::api::{Carve, FormatOptions};
use carve::{RenderOptions, render};

#[test]
fn terminal_runs_match_the_final_attribute_line() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    let render_opts = RenderOptions::default();
    for prefix in ["", "> ", "> > ", "- ", "  "] {
        let next = if prefix == "- " { "  " } else { prefix };
        let start = format!("{prefix}{{#old .first k=old}}\n{next}");
        for head in ["::: note", "::: toc", "::: card", "```js", "```"] {
            let body = format!("\n{next}x\n{next}{}\n", &head[..3]);
            for meta in ["", " \"Title\"", " [group]", " \"T{x}\" [a{b}]"] {
                for gap in ["", " "] {
                    for attrs in ["{.x}", "{#new}", "{k=v}{.x}", "{:de}", "{title=\"a } b\"}"] {
                        let input = format!("{start}{head}{meta}{gap}{attrs}{body}");
                        let above = format!("{start}{attrs}\n{next}{head}{meta}{body}");
                        assert_eq!(
                            render(&input, &render_opts),
                            render(&above, &render_opts),
                            "{input}"
                        );
                        let fmt = |s: &str| carve.format(s, &opts).expect("representable fence");
                        assert_eq!(fmt(&input), fmt(&above), "{input}");
                    }
                }
            }
        }
    }
}

#[test]
fn lint_keeps_placement_warnings_and_only_reads_attached_attributes() {
    use carve::lint::{LintOptions, lint};
    for (source, code, present) in [
        (
            "::: |\n::: note {kbd=x}\n:::",
            "semantic-attribute-outside-span",
            false,
        ),
        (
            ":::: figure\n::: figure {.x}\nx\n:::\n::::",
            "figure-group-nested",
            true,
        ),
        (
            "> ::: footnotes{.x}\n> :::",
            "footnotes-placement-in-container",
            true,
        ),
        (
            "{.a}\n%% comment\n::: note {kbd=x}\na\n:::",
            "semantic-attribute-outside-span",
            true,
        ),
        (
            "{.a}\n%%%\n{kbd=x}\n%%%",
            "semantic-attribute-outside-span",
            false,
        ),
        ("{.a}\n:::{kbd=x}", "semantic-attribute-outside-span", false),
    ] {
        let findings = lint(source, &LintOptions::default());
        assert_eq!(findings.iter().any(|d| d.code == code), present, "{source}");
    }
}

#[test]
fn table_facts_use_only_the_language_and_the_merged_header_count() {
    use carve::api::{TableSourceFormat, parse_with_layout};
    for (language, attrs, body, format) in [
        (
            "csv",
            "table #tsv header-rows=1",
            "a,b\nc,d",
            TableSourceFormat::Csv,
        ),
        (
            " tsv",
            "table Header-Rows=1",
            "a\tb\nc\td",
            TableSourceFormat::Tsv,
        ),
    ] {
        let input = format!("{{header-rows=0}}\n```{language} {{{attrs}}}\n{body}\n```");
        let parsed = parse_with_layout(&input, &carve::ParseOptions::default()).expect("table");
        let record = parsed.layout.record().expect("layout");
        let table = record
            .nodes
            .iter()
            .find(|n| n.source_format.is_some())
            .expect("table layout");
        assert_eq!(table.source_format, Some(format));
        assert_eq!(table.header_rows, Some(1));
        let formatted = Carve::new()
            .format(&input, &FormatOptions::default())
            .expect("format");
        assert!(formatted.contains("header-rows=1"), "{formatted}");
        assert!(
            formatted.contains(&format!("```{}", language.trim())),
            "{formatted}"
        );
    }
}

#[test]
fn empty_header_count_is_an_explicit_one() {
    let source = "```csv {table header-rows}\na,b\nc,d\n```";
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("table");
    assert!(formatted.contains("header-rows=1"), "{formatted}");
}

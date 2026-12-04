//! carve-js#5935: math directly followed by a code span keeps 0.1.17's
//! braced comment between them. Expected values are carve-js 9e3dce9e
//! (`gfm-math-code-5935.test.ts`).

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn import(input: &str, format: ImportFormat) -> carve::api::Imported {
    Carve::new()
        .import_from(
            input,
            format,
            &{
                let mut value = ImportOptions::default();
                value.math = true;
                value
            },
            &LossOptions::default(),
        )
        .expect("import")
}

#[test]
fn math_glued_to_a_code_span_keeps_both_nodes() {
    for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
        let result = import("$x$`c`\n", format);
        assert_eq!(result.source, "$`x`{%%}`c`\n");
        let html = Carve::new()
            .render(&result.source, &Options::default())
            .unwrap();
        assert_eq!(
            html,
            "<p><span class=\"math inline\" role=\"math\">\\(x\\)</span><code>c</code></p>"
        );
    }
}

#[test]
fn display_math_and_nested_spans_separate_and_spaced_or_reversed_pairs_do_not() {
    let source = |input: &str| import(input, ImportFormat::Gfm).source;
    assert_eq!(source("$$x$$`c`"), "$$`x`{%%}`c`\n");
    assert_eq!(source("a *b $x$`c`* d"), "a /b $`x`{%%}`c`/ d\n");
    assert_eq!(source("$x$ `c`"), "$`x` `c`\n");
    assert_eq!(source("`c`$x$"), "`c`$`x`\n");
}

#[test]
fn a_long_run_of_pairs_separates() {
    let input = "$x$`c`".repeat(20_000);
    let expected = format!("{}\n", "$`x`{%%}`c`".repeat(20_000));
    assert_eq!(import(&input, ImportFormat::Gfm).source, expected);
}

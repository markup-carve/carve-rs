use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions, Target};

#[test]
fn a_dropped_first_line_leaves_no_empty_line() {
    let cases = [
        (
            "a\n\n`\\newpage`{=latex}\nb\n\n- `x`{=latex}\n  c\n\n> `x`{=latex}\n> d\n",
            "a\n\nb\n\n- c\n\n> d\n",
        ),
        ("a\n\n```=html\n```\n\nb\n", "a\n\nb\n"),
        ("`x`{=latex}\n- a\n", "\\- a\n"),
        ("`x`{=latex}\n1. a\n", "1\\. a\n"),
        ("[^n]: `x`{=latex}\n  d\n\nx[^n]\n", "x[^n]\n\n[^n]: d\n"),
        ("a\n`x`{=latex}\nb\n", "a\nb\n"),
    ];
    for (source, expected) in cases {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let written =
            export::export_to(Target::Markdown, &tree, &ExportOptions::default()).unwrap();
        assert_eq!(written.output, expected, "{source:?}");
    }
}

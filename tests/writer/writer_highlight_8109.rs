use carve::api::{Carve, FormatOptions};
use carve::lint::{LintOptions, lint};

fn highlight_count(source: &str) -> usize {
    let mut options = LintOptions::default();
    options.upgrade = true;
    lint(source, &options)
        .iter()
        .filter(|finding| finding.code == "deprecated-bare-highlight")
        .count()
}

#[test]
fn operator_equals_stays_typed_in_lint_and_format() {
    let carve = Carve::new();
    for source in [
        "a<=>b, x <=> y\n",
        "f >=> g, f <=< g, x =>= y\n",
        "a =>b= c\n",
        "a =b=> c\n",
        "=a=<https://example.com>\n",
        "<https://example.com>=a=\n",
        "=a=</#ref>\n",
        "</#ref>=a=\n",
    ] {
        assert_eq!(highlight_count(source), 0, "{source:?}");
        assert_eq!(
            carve
                .format(source, &FormatOptions::default())
                .expect("format"),
            source
        );
    }
}

#[test]
fn ordinary_highlight_still_reports_and_escapes() {
    let carve = Carve::new();
    for (source, expected) in [
        ("a =h= c\n", "a \\=h= c\n"),
        ("<https://a.b>{.c}=h=\n", "<https://a.b>{.c}\\=h=\n"),
    ] {
        assert_eq!(highlight_count(source), 1, "{source:?}");
        assert_eq!(
            carve
                .format(source, &FormatOptions::default())
                .expect("format"),
            expected
        );
    }
    assert_eq!(highlight_count("a =b=> c\n\nx =h= c\n"), 1);
}
